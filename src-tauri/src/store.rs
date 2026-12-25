//! In-memory session store. Log updates replace a session; newer hooks win.

use crate::model::{build_snapshot, Agent, PetState, Session, Snapshot, PRUNE_MS};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct HookUpdate {
    pub agent: Agent,
    pub id: String,
    pub cwd: Option<String>,
    /// Optional title supplied by event bridges that know the prompt title.
    pub title: Option<String>,
    pub state: PetState,
    pub detail: Option<String>,
    pub new_turn: bool,
    pub updated_at: i64,
}

#[derive(Default, Debug)]
pub struct Store {
    sessions: HashMap<String, Session>,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace a log-derived session unless the store holds a newer update.
    pub fn upsert(&mut self, mut session: Session) -> bool {
        if let Some(existing) = self.sessions.get(&session.key) {
            if existing.updated_at > session.updated_at {
                return false;
            }
        }
        let elapsed = session.updated_at;
        session.effective = session.effective_state(elapsed);
        self.sessions.insert(session.key.clone(), session);
        true
    }

    /// Hooks are authoritative for state/detail but never replace the title,
    /// and only fill cwd when the log source hasn't supplied one.
    pub fn apply_hook(&mut self, update: HookUpdate) -> Session {
        let key = format!("{}:{}", update.agent.as_str(), update.id);
        if let Some(session) = self.sessions.get_mut(&key) {
            session.state = update.state;
            if let Some(title) = update.title.as_deref().map(str::trim).filter(|title| !title.is_empty()) {
                session.title = title.to_string();
            }
            session.detail = update.detail.clone().unwrap_or_default();
            session.updated_at = update.updated_at;
            if session.cwd.is_empty() {
                if let Some(cwd) = update.cwd.as_deref() {
                    session.set_cwd(cwd);
                }
            }
            if update.new_turn {
                session.turn_started_at = Some(update.updated_at);
                session.progress = None;
            }
            session.effective = session.effective_state(update.updated_at);
            return session.clone();
        }

        let mut session = Session::new(update.agent, update.id, update.updated_at);
        session.state = update.state;
        if let Some(title) = update.title.as_deref().map(str::trim).filter(|title| !title.is_empty()) {
            session.title = title.to_string();
        }
        session.detail = update.detail.unwrap_or_default();
        if let Some(cwd) = update.cwd.as_deref() {
            session.set_cwd(cwd);
        }
        if update.new_turn {
            session.turn_started_at = Some(update.updated_at);
        }
        session.effective = session.effective_state(update.updated_at);
        self.sessions.insert(key, session.clone());
        session
    }

    pub fn drop_agent(&mut self, agent: Agent) -> usize {
        let before = self.sessions.len();
        self.sessions.retain(|_, session| session.agent != agent);
        before - self.sessions.len()
    }

    pub fn prune(&mut self, now_ms: i64) -> usize {
        let before = self.sessions.len();
        self.sessions
            .retain(|_, session| now_ms.saturating_sub(session.updated_at) <= PRUNE_MS);
        before - self.sessions.len()
    }

    pub fn snapshot(&self, now_ms: i64) -> Snapshot {
        let sessions: Vec<Session> = self.sessions.values().cloned().collect();
        build_snapshot(&sessions, now_ms)
    }

    pub fn get(&self, key: &str) -> Option<&Session> {
        self.sessions.get(key)
    }

    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LIVE_MS, PRUNE_MS};

    fn log_session(id: &str, state: PetState, updated_at: i64) -> Session {
        let mut s = Session::new(Agent::Claude, id, updated_at);
        s.state = state;
        s.title = "Log title".into();
        s.detail = "echo from log".into();
        s.set_cwd("/tmp/log-project");
        s
    }

    fn hook(agent: Agent, id: &str, state: PetState, updated_at: i64) -> HookUpdate {
        HookUpdate {
            agent,
            id: id.into(),
            cwd: Some("/tmp/hook-project".into()),
            title: None,
            state,
            detail: None,
            new_turn: false,
            updated_at,
        }
    }

    #[test]
    fn upsert_inserts_a_session() {
        let mut store = Store::new();
        assert!(store.upsert(log_session("a", PetState::Working, 10)));
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("claude:a").unwrap().detail, "echo from log");
    }

    #[test]
    fn newer_log_update_replaces_the_whole_session() {
        let mut store = Store::new();
        store.upsert(log_session("a", PetState::Working, 10));
        let mut next = log_session("a", PetState::Done, 20);
        next.detail.clear();
        assert!(store.upsert(next));
        let s = store.get("claude:a").unwrap();
        assert_eq!(s.state, PetState::Done);
        assert_eq!(s.detail, "");
        assert_eq!(s.updated_at, 20);
    }

    #[test]
    fn older_log_update_is_ignored_after_a_hook() {
        let mut store = Store::new();
        store.apply_hook(hook(Agent::Claude, "a", PetState::Waiting, 20));
        assert!(!store.upsert(log_session("a", PetState::Working, 10)));
        assert_eq!(store.get("claude:a").unwrap().state, PetState::Waiting);
    }

    #[test]
    fn equal_timestamp_log_update_is_accepted() {
        let mut store = Store::new();
        store.apply_hook(hook(Agent::Claude, "a", PetState::Waiting, 20));
        assert!(store.upsert(log_session("a", PetState::Done, 20)));
        assert_eq!(store.get("claude:a").unwrap().state, PetState::Done);
    }

    #[test]
    fn hook_creates_a_session_when_missing() {
        let mut store = Store::new();
        let s = store.apply_hook(hook(Agent::Codex, "abc", PetState::Waiting, 10));
        assert_eq!(s.key, "codex:abc");
        assert_eq!(s.project, "hook-project");
        assert_eq!(s.state, PetState::Waiting);
        assert_eq!(s.title, "");
    }

    #[test]
    fn hook_changes_state_and_clears_missing_detail() {
        let mut store = Store::new();
        let mut s = log_session("a", PetState::Working, 10);
        s.detail = "Bash echo hi".into();
        store.upsert(s);
        store.apply_hook(hook(Agent::Claude, "a", PetState::Waiting, 20));
        let s = store.get("claude:a").unwrap();
        assert_eq!(s.state, PetState::Waiting);
        assert_eq!(s.detail, "");
        assert_eq!(s.updated_at, 20);
    }

    #[test]
    fn hook_only_fills_empty_cwd_and_never_overwrites_title() {
        let mut store = Store::new();
        store.upsert(log_session("a", PetState::Working, 10));
        let mut update = hook(Agent::Claude, "a", PetState::Waiting, 20);
        update.cwd = Some("/tmp/somewhere-else".into());
        update.detail = Some("等待授权".into());
        store.apply_hook(update);
        let s = store.get("claude:a").unwrap();
        assert_eq!(s.cwd, "/tmp/log-project");
        assert_eq!(s.project, "log-project");
        assert_eq!(s.title, "Log title");
        assert_eq!(s.detail, "等待授权");
    }

    #[test]
    fn hook_title_is_applied_only_when_provided() {
        let mut store = Store::new();
        let mut s = Session::new(Agent::Deepseek, "a", 10);
        s.state = PetState::Working;
        s.title = "旧标题".into();
        store.upsert(s);
        let mut update = hook(Agent::Deepseek, "a", PetState::Working, 20);
        update.title = Some("DeepSeek Harness 会话".into());
        store.apply_hook(update);
        assert_eq!(store.get("deepseek:a").unwrap().title, "DeepSeek Harness 会话");

        let update = hook(Agent::Deepseek, "a", PetState::Done, 30);
        store.apply_hook(update);
        assert_eq!(store.get("deepseek:a").unwrap().title, "DeepSeek Harness 会话");
    }

    #[test]
    fn hook_fills_cwd_when_the_original_is_empty() {
        let mut store = Store::new();
        let s = Session::new(Agent::Claude, "a", 10);
        store.upsert(s);
        store.apply_hook(hook(Agent::Claude, "a", PetState::Thinking, 20));
        assert_eq!(store.get("claude:a").unwrap().project, "hook-project");
    }

    #[test]
    fn new_turn_resets_turn_start_and_progress() {
        let mut store = Store::new();
        let mut s = log_session("a", PetState::Done, 10);
        s.turn_started_at = Some(1);
        s.progress = Some([1, 3]);
        store.upsert(s);
        let mut update = hook(Agent::Claude, "a", PetState::Thinking, 20);
        update.new_turn = true;
        store.apply_hook(update);
        let s = store.get("claude:a").unwrap();
        assert_eq!(s.turn_started_at, Some(20));
        assert_eq!(s.progress, None);
    }

    #[test]
    fn new_turn_on_a_new_hook_session_sets_turn_start() {
        let mut update = hook(Agent::Codex, "abc", PetState::Thinking, 20);
        update.new_turn = true;
        let mut store = Store::new();
        let s = store.apply_hook(update);
        assert_eq!(s.turn_started_at, Some(20));
    }

    #[test]
    fn non_new_turn_hook_keeps_turn_start_and_progress() {
        let mut store = Store::new();
        let mut s = log_session("a", PetState::Working, 10);
        s.turn_started_at = Some(1);
        s.progress = Some([1, 3]);
        store.upsert(s);
        store.apply_hook(hook(Agent::Claude, "a", PetState::Waiting, 20));
        let s = store.get("claude:a").unwrap();
        assert_eq!(s.turn_started_at, Some(1));
        assert_eq!(s.progress, Some([1, 3]));
    }

    #[test]
    fn drop_agent_removes_only_that_source() {
        let mut store = Store::new();
        store.upsert(log_session("a", PetState::Working, 10));
        let mut codex = Session::new(Agent::Codex, "b", 10);
        codex.state = PetState::Working;
        store.upsert(codex);
        assert_eq!(store.drop_agent(Agent::Claude), 1);
        assert!(store.get("claude:a").is_none());
        assert!(store.get("codex:b").is_some());
        assert_eq!(store.drop_agent(Agent::Swork), 0);
    }

    #[test]
    fn prune_removes_sessions_older_than_two_hours() {
        let mut store = Store::new();
        store.upsert(log_session("old", PetState::Working, 0));
        store.upsert(log_session("kept", PetState::Working, PRUNE_MS));
        assert_eq!(store.prune(PRUNE_MS + 1), 1);
        assert!(store.get("claude:old").is_none());
        assert!(store.get("claude:kept").is_some());
    }

    #[test]
    fn snapshot_reads_effective_state_at_the_requested_time() {
        let mut store = Store::new();
        store.upsert(log_session("a", PetState::Done, 100));
        assert_eq!(store.snapshot(100).state, PetState::Done);
        assert_eq!(store.snapshot(100 + crate::model::DONE_SHOW_MS + 1).state, PetState::Idle);
        assert!(store.snapshot(100 + LIVE_MS + 1).sessions.is_empty());
    }
}
