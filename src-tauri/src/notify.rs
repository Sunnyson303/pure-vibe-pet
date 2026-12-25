//! Pure notification decisions. OS interaction lives in the runtime module.

use crate::model::{PetState, Session, Snapshot};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub session_key: String,
    pub title: String,
    pub body: String,
    pub cwd: String,
}

#[derive(Default, Debug)]
pub struct Notifier {
    initialized: bool,
    last_states: HashMap<String, PetState>,
}

fn duration_text(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    if seconds < 60 {
        format!("{seconds} 秒")
    } else {
        format!("{} 分 {} 秒", seconds / 60, seconds % 60)
    }
}

fn notification_title(session: &Session) -> String {
    let project = if session.project.trim().is_empty() {
        "未知项目"
    } else {
        session.project.trim()
    };
    format!("{} · {project}", session.agent.display_name())
}

impl Notifier {
    /// Observe one snapshot. The first call only seeds the baseline so startup
    /// never floods the user with historical events. Notification preferences
    /// are applied by the caller after this runs; observing continues even
    /// while notifications are muted.
    pub fn observe(&mut self, snapshot: &Snapshot, now_ms: i64) -> Vec<Notification> {
        let first_observation = !self.initialized;
        let mut out = Vec::new();
        for session in &snapshot.sessions {
            let previous = self.last_states.get(&session.key).copied();
            if !first_observation {
                let state = session.effective;
                let body = match state {
                    PetState::Waiting if previous != Some(PetState::Waiting) => {
                        let detail = session.detail.trim();
                        Some(if detail.is_empty() {
                            "等你确认".to_string()
                        } else {
                            detail.to_string()
                        })
                    }
                    PetState::Error if previous.is_some() && previous != Some(PetState::Error) => {
                        Some("任务出错了".to_string())
                    }
                    PetState::Done
                        if matches!(
                            previous,
                            Some(PetState::Thinking)
                                | Some(PetState::Working)
                                | Some(PetState::Waiting)
                        ) =>
                    {
                        let duration = session
                            .turn_started_at
                            .map(|started| now_ms.saturating_sub(started));
                        match duration {
                            Some(ms) if ms < 10_000 => None,
                            Some(ms) => {
                                let mut body = format!("任务完成，用时 {}", duration_text(ms));
                                let trimmed: String = session.title.trim().chars().take(40).collect();
                                if !trimmed.is_empty() {
                                    body.push('\n');
                                    body.push_str(&trimmed);
                                }
                                Some(body)
                            }
                            None => Some("任务完成，用时未知".to_string()),
                        }
                    }
                    _ => None,
                };
                if let Some(body) = body {
                    out.push(Notification {
                        session_key: session.key.clone(),
                        title: notification_title(session),
                        body,
                        cwd: session.cwd.clone(),
                    });
                }
            }
            self.last_states.insert(session.key.clone(), session.effective);
        }
        self.initialized = true;
        out
    }
}

/// A session cwd comes from external log files, so only an absolute existing
/// directory is ever handed to the macOS `open` utility.
pub fn session_directory(session: &Session) -> Option<PathBuf> {
    safe_directory(&session.cwd)
}

pub fn safe_directory(cwd: &str) -> Option<PathBuf> {
    let path = Path::new(cwd);
    if cwd.is_empty() || !path.is_absolute() {
        return None;
    }
    if std::fs::metadata(path).map(|meta| meta.is_dir()).unwrap_or(false) {
        Some(path.to_path_buf())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Agent, LIVE_MS};

    fn session(id: &str, state: PetState, now: i64) -> Session {
        let mut s = Session::new(Agent::Claude, id, now);
        s.state = state;
        s.effective = state;
        s.project = "demo".into();
        s.title = "A useful session title".into();
        s
    }

    fn seeded(sessions: &[Session], now: i64) -> Notifier {
        let mut notifier = Notifier::default();
        let snapshot = Snapshot {
            state: PetState::Working,
            sessions: sessions.to_vec(),
        };
        assert!(notifier.observe(&snapshot, now).is_empty());
        notifier
    }

    #[test]
    fn first_observation_never_notifies() {
        let now = 1_000_000;
        let snap = Snapshot {
            state: PetState::Waiting,
            sessions: vec![session("a", PetState::Waiting, now)],
        };
        let mut notifier = Notifier::default();
        assert!(notifier.observe(&snap, now).is_empty());
        assert!(notifier.observe(&snap, now).is_empty());
    }

    #[test]
    fn entering_waiting_notifies_with_detail() {
        let now = 1_000_000;
        let before = vec![session("a", PetState::Working, now)];
        let mut notifier = seeded(&before, now);
        let mut after = session("a", PetState::Waiting, now + 1);
        after.detail = "等待授权".into();
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Waiting,
                sessions: vec![after],
            },
            now + 1,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Claude Code · demo");
        assert_eq!(out[0].body, "等待授权");
        assert_eq!(out[0].session_key, "claude:a");
    }

    #[test]
    fn waiting_without_detail_uses_the_default_body() {
        let now = 1_000_000;
        let mut notifier = seeded(&[session("a", PetState::Working, now)], now);
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Waiting,
                sessions: vec![session("a", PetState::Waiting, now)],
            },
            now,
        );
        assert_eq!(out[0].body, "等你确认");
    }

    #[test]
    fn repeated_waiting_does_not_notify_again() {
        let now = 1_000_000;
        let mut notifier = seeded(&[session("a", PetState::Working, now)], now);
        let waiting = Snapshot {
            state: PetState::Waiting,
            sessions: vec![session("a", PetState::Waiting, now)],
        };
        assert_eq!(notifier.observe(&waiting, now).len(), 1);
        assert!(notifier.observe(&waiting, now + 1).is_empty());
        assert!(notifier.observe(&waiting, now + 2).is_empty());
    }

    #[test]
    fn waiting_notifies_again_after_leaving_and_returning() {
        let now = 1_000_000;
        let mut notifier = seeded(&[session("a", PetState::Waiting, now)], now);
        notifier.observe(
            &Snapshot {
                state: PetState::Thinking,
                sessions: vec![session("a", PetState::Thinking, now)],
            },
            now,
        );
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Waiting,
                sessions: vec![session("a", PetState::Waiting, now)],
            },
            now,
        );
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn error_is_not_reported_for_a_session_first_seen_in_error() {
        let now = 1_000_000;
        let mut notifier = seeded(&[], now);
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Error,
                sessions: vec![session("a", PetState::Error, now)],
            },
            now,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn entering_error_notifies_once() {
        let now = 1_000_000;
        let mut notifier = seeded(&[session("a", PetState::Working, now)], now);
        let snap = Snapshot {
            state: PetState::Error,
            sessions: vec![session("a", PetState::Error, now)],
        };
        let out = notifier.observe(&snap, now);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].body, "任务出错了");
        assert!(notifier.observe(&snap, now + 1).is_empty());
    }

    #[test]
    fn fast_completion_is_silent() {
        let now = 1_000_000;
        let mut before = session("a", PetState::Working, now);
        before.turn_started_at = Some(now - 9_999);
        let mut notifier = seeded(&[before], now);
        let mut done = session("a", PetState::Done, now);
        done.turn_started_at = Some(now - 9_999);
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Done,
                sessions: vec![done],
            },
            now,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn completion_at_ten_seconds_notifies_with_duration_and_title() {
        let now = 1_000_000;
        let mut before = session("a", PetState::Working, now);
        before.turn_started_at = Some(now - 10_000);
        let mut notifier = seeded(&[before.clone()], now);
        let mut done = before.clone();
        done.state = PetState::Done;
        done.effective = PetState::Done;
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Done,
                sessions: vec![done],
            },
            now,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].body,
            "任务完成，用时 10 秒\nA useful session title"
        );
    }

    #[test]
    fn completion_from_thinking_or_waiting_also_notifies() {
        for state in [PetState::Thinking, PetState::Waiting] {
            let now = 1_000_000;
            let mut before = session("a", state, now);
            before.turn_started_at = Some(now - 65_000);
            let mut notifier = seeded(&[before.clone()], now);
            let mut done = before;
            done.state = PetState::Done;
            done.effective = PetState::Done;
            let out = notifier.observe(
                &Snapshot {
                    state: PetState::Done,
                    sessions: vec![done],
                },
                now,
            );
            assert_eq!(out.len(), 1);
            assert!(out[0].body.contains("1 分 5 秒"));
        }
    }

    #[test]
    fn completion_from_idle_or_a_first_seen_done_is_silent() {
        let now = 1_000_000;
        let mut before = session("a", PetState::Idle, now);
        before.turn_started_at = Some(now - 20_000);
        let mut notifier = seeded(&[before.clone()], now);
        let mut done = before;
        done.state = PetState::Done;
        done.effective = PetState::Done;
        assert!(notifier
            .observe(
                &Snapshot {
                    state: PetState::Done,
                    sessions: vec![done],
                },
                now
            )
            .is_empty());
    }

    #[test]
    fn completion_with_unknown_duration_notifies() {
        let now = 1_000_000;
        let before = session("a", PetState::Working, now);
        let mut notifier = seeded(std::slice::from_ref(&before), now);
        let mut done = before;
        done.state = PetState::Done;
        done.effective = PetState::Done;
        done.turn_started_at = None;
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Done,
                sessions: vec![done],
            },
            now,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].body, "任务完成，用时未知");
    }

    #[test]
    fn long_titles_are_truncated_to_forty_characters() {
        let now = 1_000_000;
        let mut before = session("a", PetState::Working, now);
        before.turn_started_at = Some(now - 20_000);
        let mut notifier = seeded(&[before.clone()], now);
        let mut done = before;
        done.state = PetState::Done;
        done.effective = PetState::Done;
        done.title = "字".repeat(100);
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Done,
                sessions: vec![done],
            },
            now,
        );
        let title_line = out[0].body.split('\n').nth(1).unwrap();
        assert_eq!(title_line.chars().count(), 40);
    }

    #[test]
    fn same_done_state_is_not_repeated() {
        let now = 1_000_000;
        let mut before = session("a", PetState::Working, now);
        before.turn_started_at = Some(now - 20_000);
        let mut notifier = seeded(&[before.clone()], now);
        let mut done = before;
        done.state = PetState::Done;
        done.effective = PetState::Done;
        let snap = Snapshot {
            state: PetState::Done,
            sessions: vec![done],
        };
        assert_eq!(notifier.observe(&snap, now).len(), 1);
        assert!(notifier.observe(&snap, now + 1).is_empty());
    }

    #[test]
    fn only_absolute_existing_directories_are_safe_to_open() {
        let temp = std::env::temp_dir().join(format!("vibe-pet-notify-test-{}", std::process::id()));
        std::fs::create_dir_all(&temp).unwrap();
        let file = temp.join("file.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(safe_directory(temp.to_str().unwrap()), Some(temp.clone()));
        assert_eq!(safe_directory(file.to_str().unwrap()), None);
        assert_eq!(safe_directory("relative/path"), None);
        assert_eq!(safe_directory(""), None);
        assert_eq!(safe_directory("/definitely/not/a/real/directory/xyz"), None);
        std::fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn session_directory_reads_the_log_cwd() {
        let temp = std::env::temp_dir().join(format!("vibe-pet-notify-session-{}", std::process::id()));
        std::fs::create_dir_all(&temp).unwrap();
        let now = 1_000_000;
        let mut s = session("a", PetState::Working, now);
        s.cwd = temp.to_string_lossy().into_owned();
        assert_eq!(session_directory(&s), Some(temp.clone()));
        s.cwd = "relative".into();
        assert_eq!(session_directory(&s), None);
        std::fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn muted_observation_still_advances_the_baseline() {
        let now = 1_000_000;
        let mut notifier = seeded(&[session("a", PetState::Working, now)], now);
        // Muted caller simply discards the returned action but still observes.
        let first = notifier.observe(
            &Snapshot {
                state: PetState::Waiting,
                sessions: vec![session("a", PetState::Waiting, now)],
            },
            now,
        );
        assert_eq!(first.len(), 1);
        let later = notifier.observe(
            &Snapshot {
                state: PetState::Waiting,
                sessions: vec![session("a", PetState::Waiting, now)],
            },
            now + 1,
        );
        assert!(later.is_empty());
    }

    #[test]
    fn snapshot_state_does_not_leak_stale_errors_into_observation() {
        let now = 1_000_000;
        let mut old_error = session("a", PetState::Error, now);
        old_error.updated_at = now;
        let mut notifier = seeded(&[old_error.clone()], now);
        let mut aged = old_error;
        aged.updated_at = now - 30_000;
        aged.effective = PetState::Idle;
        let out = notifier.observe(
            &Snapshot {
                state: PetState::Idle,
                sessions: vec![aged],
            },
            now,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn very_old_snapshot_is_still_observed_without_noise() {
        let now = 1_000_000;
        let old = session("a", PetState::Idle, now - LIVE_MS);
        let mut notifier = Notifier::default();
        assert!(notifier
            .observe(
                &Snapshot {
                    state: PetState::Idle,
                    sessions: vec![old],
                },
                now
            )
            .is_empty());
    }
}
