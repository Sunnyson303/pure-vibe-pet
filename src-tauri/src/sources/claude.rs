//! Claude Code transcript parser.

use super::{clean_line, timestamp_ms, Tracker};
use crate::model::PetState;
use serde_json::Value;
use std::path::Path;

fn content_of(line: &Value) -> &Value {
    line.get("message")
        .and_then(|message| message.get("content"))
        .or_else(|| line.get("content"))
        .unwrap_or(&Value::Null)
}

fn text_blocks(content: &Value) -> String {
    let mut texts = Vec::new();
    if let Some(blocks) = content.as_array() {
        for block in blocks {
            if block.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        texts.push(text);
                    }
                }
            }
        }
    }
    texts.join("\n")
}

fn has_tool_result(content: &Value) -> bool {
    content
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .any(|block| block.get("type").and_then(Value::as_str) == Some("tool_result"))
        })
        .unwrap_or(false)
}

fn tool_summary(name: &str, input: &Value) -> String {
    let summary = if matches!(name, "Read" | "Edit" | "Write") {
        input
            .get("file_path")
            .or_else(|| input.get("path"))
            .and_then(Value::as_str)
            .map(|path| {
                Path::new(path)
                    .file_name()
                    .and_then(|part| part.to_str())
                    .unwrap_or(path)
                    .to_string()
            })
    } else {
        ["file_path", "command", "pattern", "url", "description"]
            .iter()
            .find_map(|key| input.get(*key).and_then(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| (!value.is_null()).then(|| value.to_string()))
            }))
    };
    match summary {
        Some(summary) if !summary.trim().is_empty() => {
            format!("{name} {}", clean_line(&summary, 200))
        }
        _ => name.to_string(),
    }
}

/// Parse one Claude Code transcript line into the shared tracker.
pub fn parse_line(tracker: &mut Tracker, line: &Value, now_ms: i64) {
    let time = timestamp_ms(line, now_ms);
    if tracker.session.cwd.is_empty() {
        if let Some(cwd) = line
            .get("cwd")
            .and_then(Value::as_str)
            .or_else(|| line.get("message").and_then(|m| m.get("cwd")).and_then(Value::as_str))
        {
            tracker.set_cwd(cwd);
        }
    }
    let kind = line.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "ai-title" => {
            if let Some(title) = line
                .get("aiTitle")
                .and_then(Value::as_str)
                .or_else(|| line.get("title").and_then(Value::as_str))
            {
                tracker.set_title(title);
            }
        }
        "user" => {
            let message = line.get("message").unwrap_or(line);
            let is_meta = line.get("isMeta").and_then(Value::as_bool).unwrap_or(false)
                || message.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
            if is_meta {
                tracker.touch(time);
                return;
            }
            let content = content_of(line);
            if let Some(text) = content.as_str() {
                let trimmed = text.trim_start();
                if trimmed.starts_with("<local-command") || trimmed.starts_with("<command-name>") {
                    tracker.touch(time);
                } else if trimmed.starts_with("[Request interrupted by user") {
                    tracker.set(PetState::Idle, None, false, time);
                } else if !trimmed.is_empty() {
                    start_turn(tracker, text, time);
                } else {
                    tracker.touch(time);
                }
            } else if content.is_array() {
                if has_tool_result(content) {
                    tracker.set(PetState::Thinking, None, false, time);
                    return;
                }
                let text = text_blocks(content);
                let trimmed = text.trim_start();
                if trimmed.starts_with("[Request interrupted by user") {
                    tracker.set(PetState::Idle, None, false, time);
                } else if !trimmed.is_empty() {
                    start_turn(tracker, &text, time);
                } else {
                    tracker.touch(time);
                }
            } else {
                tracker.touch(time);
            }
        }
        "assistant" => {
            let message = line.get("message").unwrap_or(line);
            let content = content_of(line);
            let last_tool = content.as_array().and_then(|blocks| {
                blocks
                    .iter()
                    .rev()
                    .find(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
            });
            if let Some(tool) = last_tool {
                let name = tool.get("name").and_then(Value::as_str).unwrap_or("Tool");
                let input = tool.get("input").unwrap_or(&Value::Null);
                if name == "AskUserQuestion" {
                    tracker.set(PetState::Waiting, Some("等待你回答"), false, time);
                } else {
                    let detail = tool_summary(name, input);
                    tracker.set(PetState::Working, Some(&detail), false, time);
                    if name == "TodoWrite" {
                        tracker.set_progress_value(input);
                    }
                }
            } else {
                let stop_reason = message.get("stop_reason").and_then(Value::as_str);
                let state = if matches!(stop_reason, Some("end_turn" | "stop_sequence" | "max_tokens")) {
                    PetState::Done
                } else {
                    PetState::Thinking
                };
                tracker.set(state, None, false, time);
            }
        }
        _ => {}
    }
}

fn start_turn(tracker: &mut Tracker, prompt: &str, time: i64) {
    if tracker.session.title.is_empty() {
        tracker.set_title(prompt);
    }
    tracker.set(PetState::Thinking, None, true, time);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Agent;
    use crate::sources::Tracker;
    use serde_json::json;

    fn tracker() -> Tracker {
        Tracker::new(Agent::Claude, "abc", 100)
    }

    #[test]
    fn user_prompt_starts_a_turn_and_sets_the_first_title() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"user","message":{"content":"Fix the failing test"},"cwd":"/tmp/demo"}),
            200,
        );
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.title, "Fix the failing test");
        assert_eq!(t.session.turn_started_at, Some(200));
        assert_eq!(t.session.project, "demo");
        parse_line(
            &mut t,
            &json!({"type":"user","message":{"content":"Another question"}}),
            300,
        );
        assert_eq!(t.session.title, "Fix the failing test");
        assert_eq!(t.session.turn_started_at, Some(300));
    }

    #[test]
    fn title_lines_override_the_prompt_title() {
        let mut t = tracker();
        parse_line(&mut t, &json!({"type":"ai-title","aiTitle":"Short title"}), 200);
        assert_eq!(t.session.title, "Short title");
    }

    #[test]
    fn meta_and_command_messages_only_refresh_the_time() {
        for content in ["<local-command>stuff", "<command-name>/clear</command-name>"] {
            let mut t = tracker();
            t.set(PetState::Working, Some("Bash ls"), false, 100);
            parse_line(&mut t, &json!({"type":"user","message":{"content":content}}), 200);
            assert_eq!(t.session.state, PetState::Working);
            assert_eq!(t.session.detail, "Bash ls");
            assert_eq!(t.session.updated_at, 200);
        }
        let mut t = tracker();
        t.set(PetState::Working, Some("Bash ls"), false, 100);
        parse_line(&mut t, &json!({"type":"user","isMeta":true,"message":{"content":"meta"}}), 200);
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "Bash ls");
    }

    #[test]
    fn interrupted_prompt_goes_idle() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"user","message":{"content":"[Request interrupted by user for tool use]"}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Idle);
    }

    #[test]
    fn tool_result_blocks_return_to_thinking() {
        let mut t = tracker();
        t.set(PetState::Working, Some("Bash ls"), false, 100);
        parse_line(
            &mut t,
            &json!({"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.detail, "");
    }

    #[test]
    fn text_block_arrays_start_a_new_turn() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"user","message":{"content":[{"type":"text","text":"Hello from blocks"}]}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Thinking);
        assert_eq!(t.session.title, "Hello from blocks");
    }

    #[test]
    fn bash_tool_use_is_working_with_command_detail() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","name":"Bash","input":{"command":"echo hi","description":"greet"}},
                {"type":"tool_use","name":"Bash","input":{"command":"pwd"}}
            ]}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.detail, "Bash pwd");
    }

    #[test]
    fn read_edit_write_only_show_the_file_name() {
        for name in ["Read", "Edit", "Write"] {
            let mut t = tracker();
            parse_line(
                &mut t,
                &json!({"type":"assistant","message":{"content":[
                    {"type":"tool_use","name":name,"input":{"file_path":"/Users/me/demo/src/main.rs"}}
                ]}}),
                200,
            );
            assert_eq!(t.session.detail, format!("{name} main.rs"));
        }
    }

    #[test]
    fn summary_uses_the_first_present_field_in_spec_order() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","name":"Grep","input":{"url":"https://example.com","pattern":"TODO","command":"ignored"}}
            ]}}),
            200,
        );
        assert_eq!(t.session.detail, "Grep ignored");
    }

    #[test]
    fn ask_user_question_waits_for_an_answer() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","name":"AskUserQuestion","input":{}}
            ]}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Waiting);
        assert_eq!(t.session.detail, "等待你回答");
    }

    #[test]
    fn todo_write_updates_progress_and_stays_working() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","name":"TodoWrite","input":{"todos":[
                    {"content":"a","status":"completed"},
                    {"content":"b","status":"in_progress"}
                ]}}
            ]}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Working);
        assert_eq!(t.session.progress, Some([1, 2]));
    }

    #[test]
    fn stop_reasons_decide_done_or_thinking() {
        for reason in ["end_turn", "stop_sequence", "max_tokens"] {
            let mut t = tracker();
            parse_line(
                &mut t,
                &json!({"type":"assistant","message":{"stop_reason":reason,"content":[]}}),
                200,
            );
            assert_eq!(t.session.state, PetState::Done, "{reason}");
        }
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"assistant","message":{"stop_reason":"tool_use","content":[]}}),
            200,
        );
        assert_eq!(t.session.state, PetState::Thinking);
    }

    #[test]
    fn malformed_or_unknown_lines_are_ignored() {
        let mut t = tracker();
        parse_line(&mut t, &json!({"type":"progress","data":{}}), 200);
        assert!(!t.has_update);
        parse_line(&mut t, &json!({"type":"user","message":{}}), 200);
        assert!(t.has_update);
    }

    #[test]
    fn cwd_is_taken_only_from_the_first_value() {
        let mut t = tracker();
        parse_line(
            &mut t,
            &json!({"type":"user","cwd":"/tmp/first","message":{"content":"hello"}}),
            200,
        );
        parse_line(
            &mut t,
            &json!({"type":"user","cwd":"/tmp/second","message":{"content":"hello again"}}),
            300,
        );
        assert_eq!(t.session.cwd, "/tmp/first");
        assert_eq!(t.session.project, "first");
    }
}
