//! SWork v4 JSONL (zstd-compressed at rest) parser.

use super::{timestamp_ms, value_as_ms, Tracker};
use crate::model::PetState;
use serde_json::Value;

fn lookup<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .find_map(|key| value.get(*key).filter(|found| !found.is_null()))
}

fn field<'a>(line: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    lookup(line, keys)
        .or_else(|| {
            ["payload", "data"]
                .iter()
                .find_map(|container| line.get(*container).and_then(|inner| lookup(inner, keys)))
        })
        .or_else(|| {
            line.get("payload")
                .and_then(|payload| payload.get("data"))
                .and_then(|data| lookup(data, keys))
        })
}

fn field_str<'a>(line: &'a Value, keys: &[&str]) -> Option<&'a str> {
    field(line, keys).and_then(Value::as_str)
}

fn tool_name(line: &Value) -> String {
    if let Some(value) = field(line, &["toolName", "tool_name", "tool"]) {
        if let Some(name) = value.as_str() {
            return name.to_string();
        }
        if let Some(name) = value.get("name").and_then(Value::as_str) {
            return name.to_string();
        }
    }
    field_str(line, &["name"]).unwrap_or("tool").to_string()
}

fn line_type(line: &Value) -> &str {
    line.get("type")
        .and_then(Value::as_str)
        .or_else(|| line.get("event").and_then(Value::as_str))
        .unwrap_or("")
}

/// Parse one decompressed SWork record.
pub fn parse_line(tracker: &mut Tracker, line: &Value, now_ms: i64) {
    let kind = line_type(line);
    match kind {
        "session" => {
            if let Some(cwd) = field_str(line, &["cwd"]) {
                tracker.set_cwd(cwd);
            }
            if let Some(created) = field(line, &["createdAt", "created_at"]).and_then(value_as_ms) {
                tracker.session.updated_at = created;
                tracker.session.effective = tracker.session.effective_state(created);
                tracker.has_update = true;
            }
        }
        "turn/start" => {
            let time = timestamp_ms(line, now_ms);
            tracker.set(PetState::Thinking, None, true, time);
        }
        "tool/call" => {
            let time = timestamp_ms(line, now_ms);
            let name = tool_name(line);
            if name == "ask_user_question" {
                tracker.set(PetState::Waiting, Some("等待你回答"), false, time);
            } else {
                tracker.set(PetState::Working, Some(&name), false, time);
            }
        }
        "tool/result" => {
            if matches!(tracker.session.state, PetState::Working | PetState::Waiting) {
                let time = timestamp_ms(line, now_ms);
                tracker.set(PetState::Thinking, None, false, time);
            }
        }
        "approval/asked" => {
            let time = timestamp_ms(line, now_ms);
            let name = tool_name(line);
            tracker.set(PetState::Waiting, Some(&format!("等待授权 {name}")), false, time);
        }
        "approval/decided" => {
            let time = timestamp_ms(line, now_ms);
            tracker.set(PetState::Thinking, None, false, time);
        }
        "turn/end" => {
            let time = timestamp_ms(line, now_ms);
            let reason = field(line, &["reason"]).and_then(|value| {
                value
                    .as_str()
                    .or_else(|| value.get("kind").and_then(Value::as_str))
            });
            let state = match reason {
                Some("completed") => PetState::Done,
                Some("error") => PetState::Error,
                _ => PetState::Idle,
            };
            tracker.set(state, None, false, time);
        }
        "todo/write" => {
            let time = timestamp_ms(line, now_ms);
            if let Some(todos) = field(line, &["todos", "items", "plan"]).cloned() {
                tracker.set_progress_value(&todos);
            }
            tracker.touch(time);
        }
        "session/title" => {
            if let Some(title) = field_str(line, &["title", "text"]) {
                tracker.set_title(title);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Agent;
    use crate::sources::Tracker;
    use serde_json::json;

    fn tracker() -> Tracker {
        Tracker::new(Agent::Swork, "session-abc", 100)
    }

    #[test]
    fn session_sets_cwd_and_creation_time() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"session","cwd":"/tmp/swork-demo","createdAt":1_700_000_000_000i64}),
            300,
        );
        assert_eq!(t.session.cwd, "/tmp/swork-demo");
        assert_eq!(t.session.project, "swork-demo");
        assert_eq!(t.session.updated_at, 1_700_000_000_000);
        assert_eq!(t.session.state, PetState::Idle);
    }

    #[test]
    fn creation_time_accepts_seconds_and_iso_strings() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"session","createdAt":1_700_000_000}),
            300,
        );
        assert_eq!(t.session.updated_at, 1_700_000_000_000);
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"session","createdAt":"2024-01-01T00:00:00Z"}),
            300,
        );
        assert_eq!(t.session.updated_at, 1_704_067_200_000);
    }

    #[test]
    fn turn_start_and_end_cover_all_reasons() {
        let mut t = tracker();
        parse_line(&mut t, &json!({"type":"turn/start","time":200}), 100);
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.turn_started_at, Some(200));
        parse_line(&mut t, &json!({"type":"turn/end","time":300,"reason":{"kind":"completed"}}), 100);
        assert_eq!(t.session.state, PetState::Done);
        parse_line(&mut t, &json!({"type":"turn/start","time":400}), 100);
        parse_line(&mut t, &json!({"type":"turn/end","time":500,"reason":{"kind":"error"}}), 100);
        assert_eq!(t.session.state, PetState::Error);
        parse_line(&mut t, &json!({"type":"turn/start","time":600}), 100);
        parse_line(&mut t, &json!({"type":"turn/end","time":700,"reason":{"kind":"cancelled"}}), 100);
        assert_eq!(t.session.state, PetState::Idle);
        parse_line(&mut t, &json!({"type":"turn/end","time":800,"reason":"completed"}), 100);
        assert_eq!(t.session.state, PetState::Done);
    }

    #[test]
    fn tool_call_uses_the_tool_name_and_tracks_working() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"tool/call","time":200,"toolName":"read_file"}),
            100,
        );
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "read_file");
    }

    #[test]
    fn nested_payload_tool_name_is_supported() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"tool/call","time":200,"payload":{"tool":{"name":"grep"}}}),
            100,
        );
        assert_eq!(t.session.detail, "grep");
    }

    #[test]
    fn ask_user_question_waits_for_an_answer() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"tool/call","time":200,"toolName":"ask_user_question"}),
            100,
        );
        assert_eq!(t.session.state, PetState::Waiting);
        assert_eq!(t.session.detail, "等待你回答");
    }

    #[test]
    fn tool_result_returns_to_thinking_from_working_or_waiting() {
        for state in [PetState::Working, PetState::Waiting] {
            let mut t = tracker();
            t.set(state, Some("detail"), false, 100);
            parse_line(&mut t, &json!({"type":"tool/result","time":200}), 100);
            assert_eq!(t.session.state, PetState::Thinking);
            assert_eq!(t.session.detail, "");
        }
        let mut t = tracker();
        t.set(PetState::Done, None, false, 100);
        parse_line(&mut t, &json!({"type":"tool/result","time":200}), 100);
        assert_eq!(t.session.state, PetState::Done);
    }

    #[test]
    fn approval_asked_and_decided_are_mapped() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"approval/asked","time":200,"toolName":"Bash"}),
            100,
        );
        assert_eq!(t.session.state, PetState::Waiting);
        assert_eq!(t.session.detail, "等待授权 Bash");
        parse_line(&mut t, &json!({"type":"approval/decided","time":300}), 100);
        assert_eq!(t.session.state, PetState::Thinking);
    }

    #[test]
    fn todo_write_updates_progress_without_changing_state() {
        let mut t = tracker();
        t.set(PetState::Working, Some("read_file"), false, 100);
        parse_line(
            &mut t,
            &json!({"type":"todo/write","time":200,"todos":[
                {"status":"completed"},{"status":"pending"}
            ]}),
            100,
        );
        assert_eq!(t.session.progress, Some([1, 2]));
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "read_file");
    }

    #[test]
    fn title_events_set_the_session_title() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"session/title","time":200,"title":"SWork task"}),
            100,
        );
        assert_eq!(t.session.title, "SWork task");
    }

    #[test]
    fn unknown_records_are_ignored() {
        let mut t = tracker();
        parse_line(&mut t, &json!({"type":"telemetry","time":200}), 100);
        assert!(!t.has_update);
    }

    #[test]
    fn milliseconds_and_seconds_are_normalized() {
        assert_eq!(value_as_ms(&json!(1_700_000_000)), Some(1_700_000_000_000));
        assert_eq!(
            value_as_ms(&json!(1_700_000_000_000i64)),
            Some(1_700_000_000_000)
        );
        assert_eq!(value_as_ms(&json!("nope")), None);
    }

    #[test]
    fn time_field_overrides_the_current_time() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"tool/call","time":987654,"toolName":"Bash"}),
            100,
        );
        assert_eq!(t.session.updated_at, 987654);
    }
}
