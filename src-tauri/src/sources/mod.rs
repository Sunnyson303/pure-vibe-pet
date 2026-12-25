//! Log source state machines, file discovery, and incremental polling.

pub mod claude;
pub mod codex;
pub mod swork;

use crate::model::{Agent, PetState, Session, LIVE_MS, PRUNE_MS};
use crate::settings::SourceFlags;
use crate::store::Store;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const LARGE_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Tracker {
    pub session: Session,
    pub has_update: bool,
}

impl Tracker {
    pub fn new(agent: Agent, id: &str, now_ms: i64) -> Self {
        Self {
            session: Session::new(agent, id, now_ms),
            has_update: false,
        }
    }

    pub fn set(
        &mut self,
        state: PetState,
        detail: Option<&str>,
        new_turn: bool,
        now_ms: i64,
    ) {
        if new_turn {
            self.session.turn_started_at = Some(now_ms);
            self.session.progress = None;
        }
        self.session.state = state;
        self.session.detail = clean_line(detail.unwrap_or(""), 200);
        self.session.updated_at = now_ms;
        self.session.effective = self.session.effective_state(now_ms);
        self.has_update = true;
    }

    pub fn touch(&mut self, now_ms: i64) {
        self.session.updated_at = now_ms;
        self.session.effective = self.session.effective_state(now_ms);
        self.has_update = true;
    }

    pub fn set_title(&mut self, title: &str) {
        let title = clean_line(title, 120);
        if !title.is_empty() {
            self.session.title = title;
            self.has_update = true;
        }
    }

    pub fn set_cwd(&mut self, cwd: &str) {
        if !cwd.trim().is_empty() {
            self.session.set_cwd(cwd.trim());
            self.has_update = true;
        }
    }

    pub fn set_progress_value(&mut self, value: &Value) -> bool {
        match progress_from_todos(value) {
            Some(progress) => {
                self.session.progress = Some(progress);
                self.has_update = true;
                true
            }
            None => false,
        }
    }
}

pub fn clean_line(input: &str, max_chars: usize) -> String {
    let joined = input.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(max_chars).collect()
}

pub fn current_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn timestamp_ms(value: &Value, fallback: i64) -> i64 {
    if let Some(ms) = value.get("time").and_then(Value::as_i64) {
        return ms;
    }
    for key in ["timestamp", "time", "createdAt"] {
        if let Some(text) = value.get(key).and_then(Value::as_str) {
            if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(text) {
                return parsed.timestamp_millis();
            }
        }
    }
    fallback
}

fn value_as_ms(value: &Value) -> Option<i64> {
    if let Some(ms) = value.as_i64() {
        return Some(if ms < 10_000_000_000 { ms * 1000 } else { ms });
    }
    if let Some(number) = value.as_f64() {
        let ms = if number < 10_000_000_000.0 {
            number * 1000.0
        } else {
            number
        };
        return Some(ms as i64);
    }
    value
        .as_str()
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|parsed| parsed.timestamp_millis())
}

pub fn progress_from_todos(value: &Value) -> Option<[u32; 2]> {
    fn find(value: &Value) -> Option<&Vec<Value>> {
        if let Some(array) = value.as_array() {
            if array.iter().any(|entry| entry.get("status").is_some()) {
                return Some(array);
            }
        }
        if let Some(object) = value.as_object() {
            for key in ["todos", "plan", "items"] {
                if let Some(found) = object.get(key).and_then(find) {
                    return Some(found);
                }
            }
            for (key, child) in object {
                if matches!(key.as_str(), "todos" | "plan" | "items") {
                    continue;
                }
                if let Some(found) = find(child) {
                    return Some(found);
                }
            }
        }
        None
    }
    let todos = find(value)?;
    if todos.is_empty() {
        return None;
    }
    let completed = todos
        .iter()
        .filter(|entry| entry.get("status").and_then(Value::as_str) == Some("completed"))
        .count() as u32;
    Some([completed, todos.len() as u32])
}

/// A line can be split by any caller; the tracker's whitespace cleaning keeps
/// detail and title display to one line.
pub fn parse_line(tracker: &mut Tracker, line: &Value, now_ms: i64) {
    match tracker.session.agent {
        Agent::Claude => claude::parse_line(tracker, line, now_ms),
        Agent::Codex => codex::parse_line(tracker, line, now_ms),
        Agent::Swork => swork::parse_line(tracker, line, now_ms),
        // DeepSeek Harness status arrives through its native Host hook plugin.
        Agent::Deepseek => {}
    }
}

#[derive(Clone, Debug)]
pub struct SourceRoots {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub swork: PathBuf,
    pub deepseek: PathBuf,
}

impl SourceRoots {
    pub fn from_home(home: &Path) -> Self {
        Self {
            claude: home.join(".claude").join("projects"),
            codex: home.join(".codex").join("sessions"),
            swork: home.join(".swork").join("users"),
            deepseek: home.join(".dsh").join("sessions"),
        }
    }

    pub fn for_agent(&self, agent: Agent) -> &Path {
        match agent {
            Agent::Claude => &self.claude,
            Agent::Codex => &self.codex,
            Agent::Swork => &self.swork,
            Agent::Deepseek => &self.deepseek,
        }
    }
}

#[derive(Debug)]
struct TrackedFile {
    agent: Agent,
    path: PathBuf,
    size: u64,
    mtime_ms: i64,
    initialized: bool,
    offset: u64,
    carry: Vec<u8>,
    line_cursor: usize,
    tracker: Tracker,
}

impl TrackedFile {
    fn new(agent: Agent, path: PathBuf, now_ms: i64) -> Self {
        let id = session_id_for(agent, &path);
        Self {
            agent,
            path,
            size: 0,
            mtime_ms: 0,
            initialized: false,
            offset: 0,
            carry: Vec::new(),
            line_cursor: 0,
            tracker: Tracker::new(agent, &id, now_ms),
        }
    }

    fn reset(&mut self, now_ms: i64) {
        let id = self.tracker.session.id.clone();
        self.tracker = Tracker::new(self.agent, &id, now_ms);
        self.offset = 0;
        self.carry.clear();
        self.line_cursor = 0;
        self.initialized = false;
    }
}

#[derive(Debug)]
pub struct Watcher {
    roots: SourceRoots,
    tracked: HashMap<PathBuf, TrackedFile>,
    last_scan_ms: Option<i64>,
}

impl Watcher {
    pub fn new(roots: SourceRoots) -> Self {
        Self {
            roots,
            tracked: HashMap::new(),
            last_scan_ms: None,
        }
    }

    pub fn tracked_count(&self) -> usize {
        self.tracked.len()
    }

    /// Run one watcher tick. Files are only read when metadata changes, and
    /// disabled sources keep their trackers without having their files read.
    pub fn poll(
        &mut self,
        now_ms: i64,
        flags: &SourceFlags,
        resync: bool,
        store: &mut Store,
    ) {
        let should_scan = resync
            || self
                .last_scan_ms
                .map(|last| now_ms.saturating_sub(last) >= 3_000)
                .unwrap_or(true);
        if should_scan {
            self.last_scan_ms = Some(now_ms);
            self.discover(now_ms);
        }

        if resync {
            for tracked in self.tracked.values_mut() {
                if flags.is_enabled(tracked.agent) && tracked.tracker.has_update {
                    store.upsert(tracked.tracker.session.clone());
                }
            }
        }

        let mut remove = Vec::new();
        for (path, tracked) in self.tracked.iter_mut() {
            let metadata = match fs::metadata(path) {
                Ok(metadata) if metadata.is_file() => metadata,
                _ => {
                    remove.push(path.clone());
                    continue;
                }
            };
            let mtime_ms = modified_ms(&metadata);
            if now_ms.saturating_sub(mtime_ms) > PRUNE_MS {
                remove.push(path.clone());
                continue;
            }
            if !flags.is_enabled(tracked.agent) {
                continue;
            }
            let size = metadata.len();
            if tracked.initialized && tracked.mtime_ms == mtime_ms && tracked.size == size {
                continue;
            }
            match process_changed_file(tracked, size, now_ms, store) {
                Ok(()) => {
                    tracked.size = size;
                    tracked.mtime_ms = mtime_ms;
                    tracked.initialized = true;
                    if tracked.tracker.has_update {
                        store.upsert(tracked.tracker.session.clone());
                    }
                }
                Err(error) => {
                    eprintln!("Vibe Pet: 读取 {} 失败: {error}", path.display());
                }
            }
        }
        for path in remove {
            self.tracked.remove(&path);
        }
    }

    fn discover(&mut self, now_ms: i64) {
        let mut found = Vec::new();
        collect_files(&self.roots.claude, 2, &mut found);
        for path in &found {
            if path.extension().and_then(|v| v.to_str()) == Some("jsonl") {
                self.track_if_recent(Agent::Claude, path.clone(), now_ms);
            }
        }
        found.clear();
        collect_files(&self.roots.codex, 4, &mut found);
        for path in &found {
            let name = path
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or_default();
            if name.starts_with("rollout-") && name.ends_with(".jsonl") {
                self.track_if_recent(Agent::Codex, path.clone(), now_ms);
            }
        }
        found.clear();
        collect_files(&self.roots.swork, 5, &mut found);
        for path in &found {
            if path.file_name().and_then(|v| v.to_str()) == Some("session.v4.jsonl.zstd")
                && path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|v| v.to_str())
                    .map(|name| name.starts_with("session-"))
                    .unwrap_or(false)
            {
                self.track_if_recent(Agent::Swork, path.clone(), now_ms);
            }
        }
    }

    fn track_if_recent(&mut self, agent: Agent, path: PathBuf, now_ms: i64) {
        if self.tracked.contains_key(&path) {
            return;
        }
        let metadata = match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => return,
        };
        if now_ms.saturating_sub(modified_ms(&metadata)) > LIVE_MS {
            return;
        }
        self.tracked
            .insert(path.clone(), TrackedFile::new(agent, path, now_ms));
    }
}

fn collect_files(root: &Path, max_depth: usize, out: &mut Vec<PathBuf>) {
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_file() {
                out.push(path);
            } else if file_type.is_dir() && depth < max_depth {
                stack.push((path, depth + 1));
            }
        }
    }
}

fn modified_ms(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn session_id_for(agent: Agent, path: &Path) -> String {
    match agent {
        Agent::Claude => path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("session")
            .to_string(),
        Agent::Codex => {
            let stem = path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("session");
            let start = stem.len().saturating_sub(36);
            stem.get(start..).unwrap_or(stem).to_string()
        }
        Agent::Swork => path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|value| value.to_str())
            .unwrap_or("session")
            .to_string(),
        Agent::Deepseek => path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("session")
            .to_string(),
    }
}

fn process_changed_file(
    tracked: &mut TrackedFile,
    size: u64,
    now_ms: i64,
    store: &mut Store,
) -> std::io::Result<()> {
    match tracked.agent {
        Agent::Swork => process_swork(tracked, now_ms, store),
        Agent::Claude | Agent::Codex => process_jsonl(tracked, size, now_ms, store),
        Agent::Deepseek => Ok(()),
    }
}

fn process_jsonl(
    tracked: &mut TrackedFile,
    size: u64,
    now_ms: i64,
    store: &mut Store,
) -> std::io::Result<()> {
    if tracked.initialized && size < tracked.offset {
        tracked.reset(now_ms);
    }
    let first_read = !tracked.initialized;
    let large_first_read = first_read && size > LARGE_FILE_BYTES;
    let mut start = if first_read { 0 } else { tracked.offset };
    if large_first_read {
        start = size - LARGE_FILE_BYTES;
        tracked.carry.clear();
        if tracked.agent == Agent::Codex {
            // Codex only records cwd in its first line. Seed it from there
            // before the tail-only scan discards that line.
            if let Ok(mut first) = File::open(&tracked.path) {
                let mut line = String::new();
                if BufReader::new(&mut first).take(256 * 1024).read_line(&mut line).is_ok() {
                    if let Ok(value) = serde_json::from_str::<Value>(&line) {
                        codex::parse_line(&mut tracked.tracker, &value, now_ms);
                    }
                }
            }
        }
    }

    let mut file = File::open(&tracked.path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;

    let mut data = if first_read {
        Vec::new()
    } else {
        std::mem::take(&mut tracked.carry)
    };
    data.extend_from_slice(&bytes);
    let mut cursor = 0usize;
    if large_first_read && start > 0 {
        // The first retained line may be a partial line.
        match data.iter().position(|byte| *byte == b'\n') {
            Some(position) => cursor = position + 1,
            None => {
                tracked.carry = data;
                tracked.offset = start + bytes.len() as u64;
                return Ok(());
            }
        }
    }

    while let Some(relative) = data[cursor..].iter().position(|byte| *byte == b'\n') {
        let end = cursor + relative;
        let line = &data[cursor..end];
        if let Ok(text) = std::str::from_utf8(line) {
            let text = text.trim();
            if !text.is_empty() {
                if let Ok(value) = serde_json::from_str::<Value>(text) {
                    parse_line(&mut tracked.tracker, &value, now_ms);
                }
            }
        }
        cursor = end + 1;
    }
    tracked.carry = data[cursor..].to_vec();
    tracked.offset = start + bytes.len() as u64;
    let _ = store;
    Ok(())
}

fn process_swork(
    tracked: &mut TrackedFile,
    now_ms: i64,
    store: &mut Store,
) -> std::io::Result<()> {
    let bytes = fs::read(&tracked.path)?;
    let mut decoder = match zstd::stream::read::Decoder::new(&bytes[..]) {
        Ok(decoder) => decoder,
        Err(_) => return Ok(()),
    };
    let mut decoded = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    let mut clean_eof = false;
    loop {
        match decoder.read(&mut buffer) {
            Ok(0) => {
                clean_eof = true;
                break;
            }
            Ok(n) => decoded.extend_from_slice(&buffer[..n]),
            Err(_) => break,
        }
    }
    let end = if clean_eof {
        decoded.len()
    } else {
        decoded
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map(|position| position + 1)
            .unwrap_or(0)
    };
    let text = String::from_utf8_lossy(&decoded[..end]);
    let lines: Vec<&str> = text
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.len() < tracked.line_cursor {
        tracked.reset(now_ms);
    }
    if !tracked.initialized {
        tracked.line_cursor = 0;
    }
    for line in lines.iter().skip(tracked.line_cursor) {
        if let Ok(value) = serde_json::from_str::<Value>(line) {
            parse_line(&mut tracked.tracker, &value, now_ms);
        }
    }
    tracked.line_cursor = lines.len();
    let _ = store;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_home() -> PathBuf {
        let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("vibe-pet-sources-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tracker(agent: Agent) -> Tracker {
        Tracker::new(agent, "test-session", 100)
    }

    #[test]
    fn tracker_cleans_details_to_one_line_and_200_chars() {
        let mut t = tracker(Agent::Claude);
        t.set(PetState::Working, Some("echo  a\n b\tc"), false, 100);
        assert_eq!(t.session.detail, "echo a b c");
        let long = "x".repeat(400);
        t.set(PetState::Working, Some(&long), false, 100);
        assert_eq!(t.session.detail.chars().count(), 200);
    }

    #[test]
    fn tracker_truncates_titles_to_120_chars() {
        let mut t = tracker(Agent::Claude);
        t.set_title(&"字".repeat(300));
        assert_eq!(t.session.title.chars().count(), 120);
        t.set_title("line one\nline two");
        assert_eq!(t.session.title, "line one line two");
    }

    #[test]
    fn new_turn_resets_progress_and_stamps_turn_start() {
        let mut t = tracker(Agent::Claude);
        t.session.progress = Some([2, 5]);
        t.session.turn_started_at = Some(1);
        t.set(PetState::Thinking, None, true, 200);
        assert_eq!(t.session.progress, None);
        assert_eq!(t.session.turn_started_at, Some(200));
        assert_eq!(t.session.detail, "");
    }

    #[test]
    fn non_turn_updates_keep_progress_and_turn_start() {
        let mut t = tracker(Agent::Claude);
        t.session.progress = Some([2, 5]);
        t.session.turn_started_at = Some(1);
        t.set(PetState::Working, Some("Bash ls"), false, 200);
        assert_eq!(t.session.progress, Some([2, 5]));
        assert_eq!(t.session.turn_started_at, Some(1));
    }

    #[test]
    fn progress_counts_only_completed_entries() {
        let value = json!({"todos": [
            {"content": "a", "status": "completed"},
            {"content": "b", "status": "in_progress"},
            {"content": "c", "status": "pending"}
        ]});
        assert_eq!(progress_from_todos(&value), Some([1, 3]));
    }

    #[test]
    fn progress_finds_plan_arrays_and_nested_input() {
        assert_eq!(
            progress_from_todos(&json!([
                {"step": "a", "status": "completed"},
                {"step": "b", "status": "completed"}
            ])),
            Some([2, 2])
        );
        assert_eq!(
            progress_from_todos(&json!({"input": {"plan": [{"status": "completed"}, {"status": "pending"}]}})),
            Some([1, 2])
        );
    }

    #[test]
    fn progress_returns_none_for_empty_or_unrelated_values() {
        assert_eq!(progress_from_todos(&json!([])), None);
        assert_eq!(progress_from_todos(&json!({"todos": []})), None);
        assert_eq!(progress_from_todos(&json!({"foo": "bar"})), None);
        assert_eq!(progress_from_todos(&json!({"todos": [{"text": "no status"}]})), None);
    }

    #[test]
    fn timestamp_supports_numeric_and_rfc3339_fields() {
        assert_eq!(timestamp_ms(&json!({"time": 1234}), 0), 1234);
        assert_eq!(
            timestamp_ms(&json!({"timestamp": "2024-01-01T00:00:00Z"}), 0),
            1_704_067_200_000
        );
        assert_eq!(timestamp_ms(&json!({}), 77), 77);
    }

    #[test]
    fn session_ids_follow_each_sources_path_convention() {
        assert_eq!(
            session_id_for(Agent::Claude, Path::new("/x/projects/demo/abc-123.jsonl")),
            "abc-123"
        );
        let uuid = "12345678-1234-1234-1234-123456789abc";
        assert_eq!(
            session_id_for(
                Agent::Codex,
                Path::new(&format!("/x/rollout-2024-01-01T00-00-00-{uuid}.jsonl"))
            ),
            uuid
        );
        assert_eq!(
            session_id_for(
                Agent::Swork,
                Path::new("/x/users/u/sessions/w/session-abc/session.v4.jsonl.zstd")
            ),
            "session-abc"
        );
    }

    #[test]
    fn watcher_reads_a_new_small_jsonl_file() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        let now = current_ms();
        fs::write(
            dir.join("abc.jsonl"),
            format!(
                "{}\n{}\n",
                json!({"type":"user","message":{"content":"Hello there"},"cwd":"/tmp/demo"}),
                json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"echo hi"}}]}})
            ),
        )
        .unwrap();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        let s = store.get("claude:abc").unwrap();
        assert_eq!(s.state, PetState::Working);
        assert_eq!(s.detail, "Bash echo hi");
        assert_eq!(s.title, "Hello there");
        assert_eq!(s.project, "demo");
        assert!(s.turn_started_at.is_some());
        assert_eq!(watcher.tracked_count(), 1);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn watcher_consumes_only_complete_lines_until_the_next_tick() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.jsonl");
        let complete = "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Bash\",\"input\":{\"command\":\"ls\"}}]}}\n";
        let partial = "{\"type\":\"assistant\"";
        assert!(complete.starts_with(partial));
        fs::write(
            &path,
            format!("{}\n{}", json!({"type":"user","message":{"content":"First"}}), partial),
        )
        .unwrap();
        let now = current_ms();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        assert_eq!(store.get("claude:abc").unwrap().state, PetState::Thinking);

        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        use std::io::Write;
        write!(file, "{}", &complete[partial.len()..]).unwrap();
        watcher.poll(now + 1, &SourceFlags::default(), false, &mut store);
        assert_eq!(store.get("claude:abc").unwrap().state, PetState::Working);
        assert_eq!(store.get("claude:abc").unwrap().detail, "Bash ls");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn watcher_ignores_disabled_sources_and_resyncs_from_tracked_state() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.jsonl");
        fs::write(&path, "{\"type\":\"user\",\"message\":{\"content\":\"Hello\"}}\n").unwrap();
        let now = current_ms();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        assert_eq!(store.len(), 1);
        store.drop_agent(Agent::Claude);
        let flags = SourceFlags {
            claude: false,
            codex: true,
            swork: true,
            deepseek: true,
        };
        watcher.poll(now + 1, &flags, false, &mut store);
        assert!(store.is_empty());
        watcher.poll(now + 2, &SourceFlags::default(), true, &mut store);
        assert_eq!(store.get("claude:abc").unwrap().state, PetState::Thinking);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn watcher_resets_when_a_file_shrinks() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.jsonl");
        fs::write(&path, "{\"type\":\"user\",\"message\":{\"content\":\"First\"}}\n{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Bash\",\"input\":{\"command\":\"ls\"}}]}}\n").unwrap();
        let now = current_ms();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        assert_eq!(store.get("claude:abc").unwrap().state, PetState::Working);
        fs::write(&path, "{\"type\":\"assistant\",\"message\":{\"stop_reason\":\"end_turn\",\"content\":[]}}\n").unwrap();
        watcher.poll(now + 1, &SourceFlags::default(), false, &mut store);
        let s = store.get("claude:abc").unwrap();
        assert_eq!(s.state, PetState::Done);
        assert_eq!(s.detail, "");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn watcher_skips_files_that_are_already_old() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("abc.jsonl"), "{\"type\":\"stop\"}\n").unwrap();
        let now = current_ms();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now + LIVE_MS + 1000, &SourceFlags::default(), false, &mut store);
        assert_eq!(watcher.tracked_count(), 0);
        assert!(store.is_empty());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn watcher_removes_missing_files_and_prunes_old_trackers() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.jsonl");
        fs::write(&path, "{\"type\":\"user\",\"message\":{\"content\":\"Hello\"}}\n").unwrap();
        let now = current_ms();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        assert_eq!(watcher.tracked_count(), 1);
        fs::remove_file(&path).unwrap();
        watcher.poll(now + 1, &SourceFlags::default(), false, &mut store);
        assert_eq!(watcher.tracked_count(), 0);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn large_claude_file_reads_only_the_tail_and_discards_a_partial_first_line() {
        let home = temp_home();
        let projects = home.join(".claude").join("projects");
        let dir = projects.join("demo");
        fs::create_dir_all(&dir).unwrap();
        let now = current_ms();
        let filler = " ".repeat((LARGE_FILE_BYTES as usize) + 100);
        let mut content = String::new();
        content.push_str("{\"type\":\"user\",\"message\":{\"content\":\"old start\"}}\n");
        content.push_str(&format!("{{\"type\":\"ai-title\",\"aiTitle\":\"{filler}\"}}\n"));
        content.push_str("{\"type\":\"user\",\"message\":{\"content\":\"At the tail\"}}\n");
        fs::write(dir.join("abc.jsonl"), &content).unwrap();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        let s = store.get("claude:abc").unwrap();
        assert_eq!(s.state, PetState::Thinking);
        assert_eq!(s.title, "At the tail");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn large_codex_file_recovers_cwd_from_its_first_line() {
        let home = temp_home();
        let dir = home.join(".codex").join("sessions").join("2024").join("01").join("02");
        fs::create_dir_all(&dir).unwrap();
        let uuid = "12345678-1234-1234-1234-123456789abc";
        let path = dir.join(format!("rollout-2024-01-02T00-00-00-{uuid}.jsonl"));
        let filler = " ".repeat((LARGE_FILE_BYTES as usize) + 100);
        let mut content = String::new();
        content.push_str("{\"type\":\"session_meta\",\"payload\":{\"cwd\":\"/tmp/codex-project\"}}\n");
        content.push_str(&format!("{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"{filler}\"}}}}\n"));
        content.push_str("{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\"}}\n");
        fs::write(&path, &content).unwrap();
        let now = current_ms();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        let s = store.get(&format!("codex:{uuid}")).unwrap();
        assert_eq!(s.project, "codex-project");
        assert_eq!(s.state, PetState::Thinking);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn watcher_reads_zstd_swork_logs() {
        let home = temp_home();
        let dir = home
            .join(".swork")
            .join("users")
            .join("u1")
            .join("sessions")
            .join("workspace")
            .join("session-abc");
        fs::create_dir_all(&dir).unwrap();
        let now = current_ms();
        let content = format!(
            "{}\n{}\n",
            json!({"type":"session","cwd":"/tmp/swork-project","createdAt":now - 5000}),
            json!({"type":"turn/start","time":now})
        );
        let compressed = zstd::stream::encode_all(content.as_bytes(), 0).unwrap();
        fs::write(dir.join("session.v4.jsonl.zstd"), compressed).unwrap();
        let mut watcher = Watcher::new(SourceRoots::from_home(&home));
        let mut store = Store::new();
        watcher.poll(now, &SourceFlags::default(), false, &mut store);
        let s = store.get("swork:session-abc").unwrap();
        assert_eq!(s.state, PetState::Thinking);
        assert_eq!(s.project, "swork-project");
        fs::remove_dir_all(&home).unwrap();
    }
}
