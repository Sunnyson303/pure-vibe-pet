//! Mapping Claude Code / Codex / DeepSeek Harness hook payloads to store updates.

use crate::model::{Agent, PetState};
use crate::sources::clean_line;
use crate::store::HookUpdate;
use serde_json::Value;

pub const HOOK_PORT: u16 = 47821;
pub const MAX_BODY: usize = 64 * 1024;

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// Map one native hook payload. Unsupported or malformed events are ignored.
pub fn map_event(agent: Agent, body: &Value, now_ms: i64) -> Option<HookUpdate> {
    let id = text(body, "session_id")?.trim();
    if id.is_empty() {
        return None;
    }
    let event = text(body, "hook_event_name")?;
    let tool_name = text(body, "tool_name").unwrap_or("").trim();
    let detail = |s: &str| (!s.is_empty()).then(|| s.to_string());

    let (state, detail, new_turn) = match event {
        "SessionStart" | "SessionEnd" => (PetState::Idle, None, false),
        "UserPromptSubmit" => (PetState::Thinking, None, true),
        "PreToolUse" => (PetState::Working, detail(tool_name), false),
        "PostToolUse" => (PetState::Thinking, None, false),
        "PermissionRequest" => (PetState::Waiting, detail("等待授权"), false),
        "Notification" => {
            let kind = body.get("notification_type").and_then(Value::as_str);
            let waiting = match kind {
                Some(kind) => kind == "permission_prompt" || kind == "elicitation_dialog",
                None => text(body, "message")
                    .map(|message| message.to_lowercase().contains("permission"))
                    .unwrap_or(false),
            };
            if !waiting {
                return None;
            }
            (PetState::Waiting, detail("等待授权"), false)
        }
        "Stop" => (PetState::Done, None, false),
        "Idle" => (PetState::Idle, None, false),
        "Error" => (
            PetState::Error,
            text(body, "message").map(str::to_string),
            false,
        ),
        _ => return None,
    };
    // DSH knows details (its tool arguments differ from Claude's) and prompt
    // titles before it forwards an event. An explicit detail wins for every
    // event shape; legacy Claude/Codex hooks never send it.
    let detail = text(body, "detail")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| clean_line(value, 200))
        .or(detail);
    let title = text(body, "title")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| clean_line(value, 120))
        .filter(|value| !value.is_empty());

    Some(HookUpdate {
        agent,
        id: id.to_string(),
        cwd: text(body, "cwd").map(str::to_string),
        title,
        state,
        detail,
        new_turn,
        updated_at: now_ms,
    })
}

/// Parse a raw HTTP/1.1 request head and body. Only POST /hook with an
/// `agent=claude|codex|swork|deepseek` query is accepted. The caller always answers 204.
pub fn parse_request(head: &str, body: &[u8]) -> Option<(Agent, Value)> {
    if body.len() > MAX_BODY {
        return None;
    }
    let request_line = head.lines().next()?;
    let mut pieces = request_line.split_whitespace();
    if pieces.next()? != "POST" {
        return None;
    }
    let target = pieces.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/hook" {
        return None;
    }
    let agent = query
        .split('&')
        .find_map(|part| part.strip_prefix("agent="))?
        .trim();
    let agent: Agent = agent.parse().ok()?;
    let body: Value = serde_json::from_slice(body).ok()?;
    Some((agent, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(body: Value) -> Option<HookUpdate> {
        map_event(Agent::Claude, &body, 1234)
    }

    #[test]
    fn pre_tool_use_maps_to_working_with_tool_name() {
        let u = map(json!({
            "hook_event_name": "PreToolUse", "session_id": "abc",
            "tool_name": "Bash", "cwd": "/tmp/demo"
        }))
        .unwrap();
        assert_eq!(u.state, PetState::Working);
        assert_eq!(u.detail.as_deref(), Some("Bash"));
        assert_eq!(u.cwd.as_deref(), Some("/tmp/demo"));
        assert_eq!(u.updated_at, 1234);
    }

    #[test]
    fn user_prompt_submit_starts_a_new_turn() {
        let u = map(json!({"hook_event_name": "UserPromptSubmit", "session_id": "a"})).unwrap();
        assert_eq!(u.state, PetState::Thinking);
        assert!(u.new_turn);
        assert_eq!(u.detail, None);
    }

    #[test]
    fn post_tool_use_returns_to_thinking_and_clears_detail() {
        let u = map(json!({"hook_event_name": "PostToolUse", "session_id": "a"})).unwrap();
        assert_eq!(u.state, PetState::Thinking);
        assert_eq!(u.detail, None);
        assert!(!u.new_turn);
    }

    #[test]
    fn session_and_stop_events_map_to_idle_and_done() {
        let u = map(json!({"hook_event_name": "SessionStart", "session_id": "a"})).unwrap();
        assert_eq!(u.state, PetState::Idle);
        let u = map(json!({"hook_event_name": "SessionEnd", "session_id": "a"})).unwrap();
        assert_eq!(u.state, PetState::Idle);
        let u = map(json!({"hook_event_name": "Stop", "session_id": "a"})).unwrap();
        assert_eq!(u.state, PetState::Done);
    }

    #[test]
    fn permission_request_waits_for_authorization() {
        let u = map(json!({"hook_event_name": "PermissionRequest", "session_id": "a"})).unwrap();
        assert_eq!(u.state, PetState::Waiting);
        assert_eq!(u.detail.as_deref(), Some("等待授权"));
    }

    #[test]
    fn notification_permission_types_wait() {
        for kind in ["permission_prompt", "elicitation_dialog"] {
            let u = map(json!({
                "hook_event_name": "Notification", "session_id": "a",
                "notification_type": kind
            }))
            .unwrap();
            assert_eq!(u.state, PetState::Waiting);
        }
    }

    #[test]
    fn notification_other_types_are_ignored() {
        assert!(map(json!({
            "hook_event_name": "Notification", "session_id": "a",
            "notification_type": "idle_prompt"
        }))
        .is_none());
    }

    #[test]
    fn missing_notification_type_falls_back_to_permission_message() {
        for message in ["Permission needed", "Tool PERMISSION required"] {
            let u = map(json!({
                "hook_event_name": "Notification", "session_id": "a", "message": message
            }))
            .unwrap();
            assert_eq!(u.state, PetState::Waiting);
        }
        assert!(map(json!({
            "hook_event_name": "Notification", "session_id": "a", "message": "all done"
        }))
        .is_none());
    }

    #[test]
    fn missing_or_empty_session_id_is_ignored() {
        assert!(map(json!({"hook_event_name": "Stop"})).is_none());
        assert!(map(json!({"hook_event_name": "Stop", "session_id": ""})).is_none());
        assert!(map(json!({"hook_event_name": "Stop", "session_id": "   "})).is_none());
    }

    #[test]
    fn unknown_events_are_ignored() {
        assert!(map(json!({"hook_event_name": "PreCompact", "session_id": "a"})).is_none());
        assert!(map(json!({"session_id": "a"})).is_none());
    }

    #[test]
    fn codex_and_swork_are_accepted() {
        for agent in [Agent::Codex, Agent::Swork] {
            let u = map_event(
                agent,
                &json!({"hook_event_name": "Stop", "session_id": "a"}),
                1,
            )
            .unwrap();
            assert_eq!(u.agent, agent);
        }
    }

    #[test]
    fn deepseek_harness_hook_is_accepted_and_carries_title_and_detail() {
        let u = map_event(
            Agent::Deepseek,
            &json!({
                "hook_event_name": "UserPromptSubmit", "session_id": "dsh-1",
                "cwd": "/tmp/dsh-project", "title": "  A long DSH\nprompt  "
            }),
            1234,
        )
        .unwrap();
        assert_eq!(u.agent, Agent::Deepseek);
        assert_eq!(u.state, PetState::Thinking);
        assert!(u.new_turn);
        assert_eq!(u.title.as_deref(), Some("A long DSH prompt"));

        let u = map_event(
            Agent::Deepseek,
            &json!({
                "hook_event_name": "PreToolUse", "session_id": "dsh-1",
                "tool_name": "bash", "detail": "bash  echo hi\n"
            }),
            1234,
        )
        .unwrap();
        assert_eq!(u.state, PetState::Working);
        assert_eq!(u.detail.as_deref(), Some("bash echo hi"));
    }

    #[test]
    fn deepseek_error_and_idle_events_map_to_states() {
        let u = map_event(
            Agent::Deepseek,
            &json!({
                "hook_event_name": "Error", "session_id": "dsh-1",
                "message": "connection lost"
            }),
            1234,
        )
        .unwrap();
        assert_eq!(u.state, PetState::Error);
        assert_eq!(u.detail.as_deref(), Some("connection lost"));
        let u = map_event(
            Agent::Deepseek,
            &json!({"hook_event_name": "Idle", "session_id": "dsh-1"}),
            1234,
        )
        .unwrap();
        assert_eq!(u.state, PetState::Idle);
    }

    #[test]
    fn deepseek_agent_is_a_valid_hook_query() {
        let head = "POST /hook?agent=deepseek HTTP/1.1\r\nContent-Length: 2\r\n\r\n";
        let (agent, _) = parse_request(head, b"{}").unwrap();
        assert_eq!(agent, Agent::Deepseek);
    }

    #[test]
    fn hook_request_requires_post_hook_and_a_valid_agent_query() {
        let head = "POST /hook?agent=claude HTTP/1.1\r\nContent-Length: 2\r\n\r\n";
        let (agent, body) = parse_request(head, b"{}").unwrap();
        assert_eq!(agent, Agent::Claude);
        assert_eq!(body, json!({}));
        assert!(parse_request("GET /hook?agent=claude HTTP/1.1\r\n\r\n", b"{}").is_none());
        assert!(parse_request("POST /other?agent=claude HTTP/1.1\r\n\r\n", b"{}").is_none());
        assert!(parse_request("POST /hook HTTP/1.1\r\n\r\n", b"{}").is_none());
        assert!(parse_request("POST /hook?agent=unknown HTTP/1.1\r\n\r\n", b"{}").is_none());
    }

    #[test]
    fn hook_request_rejects_invalid_json_and_oversized_bodies() {
        let head = "POST /hook?agent=codex HTTP/1.1\r\n\r\n";
        assert!(parse_request(head, b"not json").is_none());
        assert!(parse_request(head, &vec![b' '; MAX_BODY + 1]).is_none());
    }
}
