//! Codex rollout JSONL parser.

use super::{clean_line, timestamp_ms, Tracker};
use crate::model::PetState;
use serde_json::Value;

fn payload(line: &Value) -> &Value {
    line.get("payload").unwrap_or(line)
}

fn parse_arguments(value: Option<&Value>) -> Option<Value> {
    match value? {
        Value::String(text) => serde_json::from_str::<Value>(text).ok(),
        other => Some(other.clone()),
    }
}

fn command_from_arguments(value: Option<&Value>) -> Option<String> {
    let parsed = parse_arguments(value)?;
    command_from_value(&parsed)
}

fn command_from_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(clean_line(text, 200)),
        Value::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect();
            (!parts.is_empty()).then(|| clean_line(&parts.join(" "), 200))
        }
        Value::Object(object) => {
            for key in ["cmd", "command"] {
                if let Some(command) = object.get(key).and_then(command_from_value) {
                    if !command.is_empty() {
                        return Some(command);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn tool_name(payload: &Value) -> &str {
    payload
        .get("name")
        .or_else(|| payload.get("tool_name"))
        .and_then(Value::as_str)
        .unwrap_or("tool")
}

/// Parse one Codex rollout line.
pub fn parse_line(tracker: &mut Tracker, line: &Value, now_ms: i64) {
    let time = timestamp_ms(line, now_ms);
    let payload = payload(line);
    let line_type = line.get("type").and_then(Value::as_str).unwrap_or("");
    match line_type {
        "session_meta" | "turn_context" => {
            if tracker.session.cwd.is_empty() {
                if let Some(cwd) = payload
                    .get("cwd")
                    .and_then(Value::as_str)
                    .or_else(|| line.get("cwd").and_then(Value::as_str))
                {
                    tracker.set_cwd(cwd);
                }
            }
        }
        "event_msg" => {
            let event = payload.get("type").and_then(Value::as_str).unwrap_or("");
            match event {
                "task_started" => tracker.set(PetState::Thinking, None, true, time),
                "task_complete" => tracker.set(PetState::Done, None, false, time),
                "turn_aborted" => tracker.set(PetState::Idle, None, false, time),
                "error" | "stream_error" => {
                    let message = payload
                        .get("message")
                        .and_then(Value::as_str)
                        .or_else(|| payload.get("error").and_then(|e| e.get("message")).and_then(Value::as_str));
                    tracker.set(PetState::Error, message, false, time);
                }
                "user_message" => {
                    if tracker.session.title.is_empty() {
                        if let Some(title) = payload
                            .get("message")
                            .and_then(Value::as_str)
                            .or_else(|| payload.get("text").and_then(Value::as_str))
                        {
                            tracker.set_title(title);
                        }
                    }
                    tracker.touch(time);
                }
                "agent_message" | "agent_reasoning"
                    if !matches!(tracker.session.state, PetState::Idle | PetState::Done) =>
                {
                    tracker.set(PetState::Thinking, None, false, time);
                }
                _ => {}
            }
        }
        "response_item" => {
            let item = payload.get("type").and_then(Value::as_str).unwrap_or("");
            match item {
                "function_call" | "custom_tool_call" => {
                    let name = tool_name(payload);
                    let raw = payload
                        .get("arguments")
                        .or_else(|| payload.get("input"))
                        .or_else(|| payload.get("args"));
                    let detail = if name == "exec_command" || name == "shell" {
                        match command_from_arguments(raw) {
                            Some(command) if !command.is_empty() => format!("shell {command}"),
                            _ => "shell".to_string(),
                        }
                    } else if name == "apply_patch" {
                        "apply_patch".to_string()
                    } else {
                        name.to_string()
                    };
                    tracker.set(PetState::Working, Some(&detail), false, time);
                    if name == "update_plan" {
                        let parsed = parse_arguments(raw);
                        let progress_source = parsed.as_ref().unwrap_or(payload);
                        tracker.set_progress_value(progress_source);
                    }
                }
                _ if item.ends_with("_output")
                    && tracker.session.state == PetState::Working =>
                {
                    tracker.set(PetState::Thinking, None, false, time);
                }
                _ => {}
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
        Tracker::new(Agent::Codex, "uuid", 100)
    }

    fn event(kind: &str) -> Value {
        json!({"type":"event_msg","payload":{"type":kind}})
    }

    #[test]
    fn session_meta_and_turn_context_seed_cwd() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"session_meta","payload":{"cwd":"/tmp/first","id":"uuid"}}),
            200,
        );
        parse_line(
            &mut t,
            &json!({"type":"turn_context","payload":{"cwd":"/tmp/second"}}),
            300,
        );
        assert_eq!(t.session.cwd, "/tmp/first");
        assert_eq!(t.session.project, "first");
    }

    #[test]
    fn turn_context_fills_cwd_when_session_meta_was_missing_it() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"turn_context","payload":{"cwd":"/tmp/context"}}),
            200,
        );
        assert_eq!(t.session.cwd, "/tmp/context");
    }

    #[test]
    fn task_started_and_complete_define_a_turn() {
        let mut t = tracker();
        parse_line(&mut t, &event("task_started"), 200);
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.turn_started_at, Some(200));
        parse_line(&mut t, &event("task_complete"), 300);
        assert_eq!(t.session.state, PetState::Done);
    }

    #[test]
    fn aborted_and_errors_map_to_idle_and_error() {
        let mut t = tracker();
        parse_line(&mut t, &event("turn_aborted"), 200);
        assert_eq!(t.session.state, PetState::Idle);
        parse_line(
            &mut t,
            &json!({"type":"event_msg","payload":{"type":"stream_error","message":"connection lost"}}),
            300,
        );
        assert_eq!(t.session.state, PetState::Error);
        assert_eq!(t.session.detail, "connection lost");
    }

    #[test]
    fn user_message_only_sets_an_empty_title() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"event_msg","payload":{"type":"user_message","message":"First prompt"}}),
            200,
        );
        assert_eq!(t.session.title, "First prompt");
        parse_line(
            &mut t,
            &json!({"type":"event_msg","payload":{"type":"user_message","message":"Second prompt"}}),
            300,
        );
        assert_eq!(t.session.title, "First prompt");
    }

    #[test]
    fn agent_messages_preserve_thinking_unless_idle_or_done() {
        let mut t = tracker();
        t.set(PetState::Idle, None, false, 100);
        parse_line(&mut t, &event("agent_message"), 200);
        assert_eq!(t.session.state, PetState::Idle);
        t.set(PetState::Working, Some("shell ls"), false, 100);
        parse_line(&mut t, &event("agent_reasoning"), 200);
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.detail, "");
        t.set(PetState::Done, None, false, 100);
        parse_line(&mut t, &event("agent_message"), 200);
        assert_eq!(t.session.state, PetState::Done);
    }

    #[test]
    fn exec_function_call_uses_the_shell_command_detail() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{
                "type":"function_call","name":"exec_command",
                "arguments":"{\"cmd\":\"echo hello\"}"
            }}),
            200,
        );
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "shell echo hello");
    }

    #[test]
    fn shell_command_can_be_an_array_and_custom_tool_call_uses_input() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{
                "type":"function_call","name":"shell",
                "arguments":{"command":["bash","-lc","pwd"]}
            }}),
            200,
        );
        assert_eq!(t.session.detail, "shell bash -lc pwd");
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{
                "type":"custom_tool_call","name":"apply_patch","input":"*** Begin Patch"
            }}),
            200,
        );
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "apply_patch");
    }

    #[test]
    fn other_tool_calls_use_the_tool_name_as_detail() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{
                "type":"function_call","name":"web_search","arguments":"{}"
            }}),
            200,
        );
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "web_search");
    }

    #[test]
    fn update_plan_function_call_sets_progress() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{
                "type":"function_call","name":"update_plan",
                "arguments":"{\"plan\":[{\"step\":\"a\",\"status\":\"completed\"},{\"step\":\"b\",\"status\":\"in_progress\"}]}"
            }}),
            200,
        );
        assert_eq!(t.session.progress, Some([1, 2]));
    }

    #[test]
    fn tool_output_returns_to_thinking_only_while_working() {
        let mut t = tracker();
        t.set(PetState::Working, Some("shell pwd"), false, 100);
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{"type":"function_call_output","output":"ok"}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.detail, "");
        t.set(PetState::Done, None, false, 100);
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{"type":"custom_tool_call_output","output":"ok"}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Done);
    }

    #[test]
    fn missing_command_degrades_to_shell() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"response_item","payload":{
                "type":"function_call","name":"shell","arguments":"{}"
            }}),
            200,
        );
        assert_eq!(t.session.detail, "shell");
    }

    #[test]
    fn unknown_records_and_payload_kinds_are_noops() {
        let mut t = tracker();
        parse_line(&mut t, &json!({"type":"compacted","payload":{}}), 200);
        parse_line(
            &mut t,
            &json!({"type":"event_msg","payload":{"type":"token_count"}}),
            200,
        );
        assert!(!t.has_update);
    }

    #[test]
    fn command_parser_handles_escaped_newlines_and_plain_strings() {
        assert_eq!(
            command_from_value(&json!({"cmd":"echo a\necho b"})),
            Some("echo a echo b".to_string())
        );
        assert_eq!(
            command_from_value(&json!("echo direct")),
            Some("echo direct".to_string())
        );
        assert_eq!(command_from_value(&json!(42)), None);
    }
}
