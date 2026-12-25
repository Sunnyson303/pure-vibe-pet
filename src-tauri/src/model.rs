//! Core data types and the state/timeout rules shared by every input source.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

pub const STALE_ACTIVE_MS: i64 = 5 * 60 * 1000;
pub const STALE_WAITING_MS: i64 = 10 * 60 * 1000;
pub const DONE_SHOW_MS: i64 = 20 * 1000;
pub const SLEEP_AFTER_MS: i64 = 10 * 60 * 1000;
pub const LIVE_MS: i64 = 30 * 60 * 1000;
pub const PRUNE_MS: i64 = 2 * 60 * 60 * 1000;
pub const MAX_VISIBLE: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Claude,
    Codex,
    Swork,
    Deepseek,
}

impl Agent {
    pub const ALL: [Agent; 4] = [Agent::Claude, Agent::Codex, Agent::Swork, Agent::Deepseek];

    pub fn as_str(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Swork => "swork",
            Agent::Deepseek => "deepseek",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
            Agent::Swork => "SWork",
            Agent::Deepseek => "DeepSeek Harness",
        }
    }
}

impl fmt::Display for Agent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Agent {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "claude" => Ok(Agent::Claude),
            "codex" => Ok(Agent::Codex),
            "swork" => Ok(Agent::Swork),
            "deepseek" => Ok(Agent::Deepseek),
            _ => Err(()),
        }
    }
}

/// Declaration order is the aggregation priority: a later variant wins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PetState {
    #[default]
    Sleeping,
    Idle,
    Done,
    Thinking,
    Working,
    Error,
    Waiting,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub key: String,
    pub agent: Agent,
    pub id: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub title: String,
    pub state: PetState,
    pub effective: PetState,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub progress: Option<[u32; 2]>,
    #[serde(default)]
    pub turn_started_at: Option<i64>,
    pub updated_at: i64,
}

impl Session {
    pub fn new(agent: Agent, id: impl Into<String>, now_ms: i64) -> Self {
        let id = id.into();
        Self {
            key: format!("{}:{id}", agent.as_str()),
            agent,
            id,
            cwd: String::new(),
            project: String::new(),
            title: String::new(),
            state: PetState::Idle,
            effective: PetState::Idle,
            detail: String::new(),
            progress: None,
            turn_started_at: None,
            updated_at: now_ms,
        }
    }

    /// Apply the display-time timeout rules without mutating the raw log state.
    pub fn effective_state(&self, now_ms: i64) -> PetState {
        let elapsed = now_ms.saturating_sub(self.updated_at);
        match self.state {
            PetState::Thinking | PetState::Working if elapsed > STALE_ACTIVE_MS => PetState::Idle,
            PetState::Waiting if elapsed > STALE_WAITING_MS => PetState::Idle,
            PetState::Done | PetState::Error if elapsed > DONE_SHOW_MS => PetState::Idle,
            state => state,
        }
    }

    pub fn set_cwd(&mut self, cwd: &str) {
        if !cwd.is_empty() {
            self.cwd = cwd.to_string();
            self.project = project_name(cwd);
        }
    }
}

/// The UI-facing project label: the final path component, or the path itself.
pub fn project_name(cwd: &str) -> String {
    let trimmed = cwd.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|part| part.to_str())
        .filter(|part| !part.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub state: PetState,
    #[serde(default)]
    pub sessions: Vec<Session>,
}

pub fn build_snapshot(sessions: &[Session], now_ms: i64) -> Snapshot {
    let mut visible: Vec<Session> = sessions
        .iter()
        .filter(|session| now_ms.saturating_sub(session.updated_at) <= LIVE_MS)
        .map(|session| {
            let mut session = session.clone();
            session.effective = session.effective_state(now_ms);
            session
        })
        .collect();

    visible.sort_by(|a, b| {
        b.effective
            .cmp(&a.effective)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.key.cmp(&b.key))
    });
    visible.truncate(MAX_VISIBLE);

    let state = sessions
        .iter()
        .filter(|session| now_ms.saturating_sub(session.updated_at) <= SLEEP_AFTER_MS)
        .map(|session| session.effective_state(now_ms))
        .max()
        .unwrap_or(PetState::Sleeping);

    Snapshot {
        state,
        sessions: visible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, state: PetState, updated_at: i64) -> Session {
        let mut s = Session::new(Agent::Claude, id, updated_at);
        s.state = state;
        s
    }

    #[test]
    fn priority_order_matches_the_spec() {
        assert!(PetState::Sleeping < PetState::Idle);
        assert!(PetState::Idle < PetState::Done);
        assert!(PetState::Done < PetState::Thinking);
        assert!(PetState::Thinking < PetState::Working);
        assert!(PetState::Working < PetState::Error);
        assert!(PetState::Error < PetState::Waiting);
    }

    #[test]
    fn waiting_is_the_highest_priority() {
        let now = 1_000_000;
        let sessions = vec![
            session("a", PetState::Error, now),
            session("b", PetState::Waiting, now),
            session("c", PetState::Working, now),
        ];
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.state, PetState::Waiting);
        assert_eq!(snap.sessions[0].id, "b");
    }

    #[test]
    fn done_ranks_below_thinking() {
        let now = 1_000_000;
        let sessions = vec![
            session("done", PetState::Done, now),
            session("thinking", PetState::Thinking, now),
        ];
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.state, PetState::Thinking);
        assert_eq!(snap.sessions[0].id, "thinking");
    }

    #[test]
    fn active_states_become_idle_after_five_minutes() {
        let now = 1_000_000;
        for state in [PetState::Thinking, PetState::Working] {
            let s = session("a", state, now - STALE_ACTIVE_MS);
            assert_eq!(s.effective_state(now), state);
            let s = session("a", state, now - STALE_ACTIVE_MS - 1);
            assert_eq!(s.effective_state(now), PetState::Idle);
        }
    }

    #[test]
    fn waiting_stays_for_ten_minutes() {
        let now = 1_000_000;
        let s = session("a", PetState::Waiting, now - STALE_WAITING_MS);
        assert_eq!(s.effective_state(now), PetState::Waiting);
        let s = session("a", PetState::Waiting, now - STALE_WAITING_MS - 1);
        assert_eq!(s.effective_state(now), PetState::Idle);
    }

    #[test]
    fn done_and_error_disappear_after_twenty_seconds() {
        let now = 1_000_000;
        for state in [PetState::Done, PetState::Error] {
            let s = session("a", state, now - DONE_SHOW_MS);
            assert_eq!(s.effective_state(now), state);
            let s = session("a", state, now - DONE_SHOW_MS - 1);
            assert_eq!(s.effective_state(now), PetState::Idle);
        }
    }

    #[test]
    fn old_sessions_are_retained_in_the_list_for_thirty_minutes() {
        let now = 1_000_000;
        let sessions = vec![session("old", PetState::Working, now - LIVE_MS)];
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.sessions.len(), 1);
        assert_eq!(snap.sessions[0].effective, PetState::Idle);
        assert_eq!(snap.state, PetState::Sleeping);
    }

    #[test]
    fn sessions_older_than_thirty_minutes_are_dropped() {
        let now = 1_000_000;
        let sessions = vec![session("gone", PetState::Working, now - LIVE_MS - 1)];
        let snap = build_snapshot(&sessions, now);
        assert!(snap.sessions.is_empty());
        assert_eq!(snap.state, PetState::Sleeping);
    }

    #[test]
    fn old_sessions_do_not_wake_the_pet() {
        let now = 1_000_000;
        let sessions = vec![session("old", PetState::Waiting, now - SLEEP_AFTER_MS - 1)];
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.sessions.len(), 1);
        assert_eq!(snap.state, PetState::Sleeping);
    }

    #[test]
    fn sessions_at_ten_minutes_still_wake_the_pet() {
        let now = 1_000_000;
        let sessions = vec![session("idle", PetState::Idle, now - SLEEP_AFTER_MS)];
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.state, PetState::Idle);
    }

    #[test]
    fn snapshot_has_at_most_six_sessions() {
        let now = 1_000_000;
        let sessions: Vec<_> = (0..10)
            .map(|i| session(&format!("s{i}"), PetState::Working, now - i))
            .collect();
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.sessions.len(), MAX_VISIBLE);
    }

    #[test]
    fn ties_are_broken_by_updated_at_descending() {
        let now = 1_000_000;
        let sessions = vec![
            session("older", PetState::Working, now - 10),
            session("newest", PetState::Working, now),
            session("middle", PetState::Working, now - 5),
        ];
        let snap = build_snapshot(&sessions, now);
        let ids: Vec<_> = snap.sessions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["newest", "middle", "older"]);
    }

    #[test]
    fn an_empty_store_is_sleeping() {
        assert_eq!(build_snapshot(&[], 42).state, PetState::Sleeping);
    }

    #[test]
    fn raw_state_is_preserved_while_effective_is_downgraded() {
        let now = 1_000_000;
        let sessions = vec![session("a", PetState::Working, now - STALE_ACTIVE_MS - 1)];
        let snap = build_snapshot(&sessions, now);
        assert_eq!(snap.sessions[0].state, PetState::Working);
        assert_eq!(snap.sessions[0].effective, PetState::Idle);
    }

    #[test]
    fn agent_parsing_and_display_are_stable() {
        for agent in Agent::ALL {
            assert_eq!(agent.as_str().parse::<Agent>(), Ok(agent));
            assert!(!agent.display_name().is_empty());
        }
        assert!("unknown".parse::<Agent>().is_err());
    }

    #[test]
    fn session_key_is_agent_and_id() {
        let s = Session::new(Agent::Codex, "abc", 1);
        assert_eq!(s.key, "codex:abc");
    }

    #[test]
    fn project_name_uses_the_last_path_component() {
        assert_eq!(project_name("/Users/me/code/vibe-pet/"), "vibe-pet");
        assert_eq!(project_name("single"), "single");
        assert_eq!(project_name(""), "");
    }

    #[test]
    fn set_cwd_updates_project_only_when_non_empty() {
        let mut s = Session::new(Agent::Claude, "abc", 1);
        s.set_cwd("/tmp/demo");
        assert_eq!(s.project, "demo");
        s.set_cwd("");
        assert_eq!(s.cwd, "/tmp/demo");
        assert_eq!(s.project, "demo");
    }

    #[test]
    fn future_timestamps_are_treated_as_fresh() {
        let s = session("future", PetState::Working, 2_000_000);
        assert_eq!(s.effective_state(1_000_000), PetState::Working);
    }
}
