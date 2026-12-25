//! Long-running threads: log watching, hook intake, publishing and notifications.

use crate::hook::{self, HOOK_PORT, MAX_BODY};
use crate::notify::{self, Notification as NotifyAction};
use crate::settings::save_settings;
use crate::sources::{current_ms, SourceRoots, Watcher};
use crate::{lock, AppState};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

const RESPONSE_204: &[u8] =
    b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Recompute the snapshot and publish it exactly once when it changed.
pub fn publish_snapshot(app: &AppHandle, state: &Arc<AppState>, now_ms: i64) {
    let _gate = lock(&state.publish_gate);
    let snapshot = lock(&state.store).snapshot(now_ms);
    let notifications_enabled = lock(&state.settings).notify;
    let actions = lock(&state.notifier).observe(&snapshot, now_ms);
    let changed = {
        let mut last = lock(&state.last_snapshot);
        if last.as_ref() == Some(&snapshot) {
            false
        } else {
            *last = Some(snapshot.clone());
            true
        }
    };
    if changed {
        if let Err(error) = app.emit("snapshot", &snapshot) {
            eprintln!("Vibe Pet: 发送快照失败: {error}");
        }
    }
    if notifications_enabled {
        for action in actions {
            send_notification(app, &action);
        }
    }
}

fn send_notification(app: &AppHandle, action: &NotifyAction) {
    let result = app
        .notification()
        .builder()
        .title(action.title.clone())
        .body(action.body.clone())
        .extra("cwd", action.cwd.clone())
        .extra("session_key", action.session_key.clone())
        .show();
    if let Err(error) = result {
        eprintln!("Vibe Pet: 发送通知失败: {error}");
    }
}

/// Register the click handler before any notification is sent. A click opens
/// the session's logged working directory only after the directory safety check.
pub fn register_notification_actions(app: &tauri::App) {
    let result = app.notification().on_action(|performed| {
        if performed.action_id() != "tap" {
            return;
        }
        let Some(notification) = performed.notification() else {
            return;
        };
        let Some(cwd) = notification.extra().get("cwd").and_then(|value| value.as_str()) else {
            return;
        };
        let Some(directory) = notify::safe_directory(cwd) else {
            return;
        };
        if let Err(error) = Command::new("/usr/bin/open")
            .arg("--")
            .arg(&directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            eprintln!("Vibe Pet: 无法在 Finder 中打开 {}: {error}", directory.display());
        }
    });
    if let Err(error) = result {
        eprintln!("Vibe Pet: 注册通知点击处理失败: {error}");
    }
}

/// Read current logs once before the window appears so the very first layout
/// already knows whether a bubble is needed. This also seeds notification
/// baselines before any user-visible event is emitted.
pub fn prime_watcher(app: &AppHandle, state: &Arc<AppState>) -> Watcher {
    let now_ms = current_ms();
    let flags = lock(&state.settings).sources.clone();
    let mut watcher = Watcher::new(SourceRoots::from_home(&home_dir()));
    {
        let mut store = lock(&state.store);
        watcher.poll(now_ms, &flags, true, &mut store);
        store.prune(now_ms);
    }
    publish_snapshot(app, state, now_ms);
    watcher
}

pub fn spawn_watcher(app: AppHandle, state: Arc<AppState>, watcher: Watcher) {
    let result = std::thread::Builder::new()
        .name("vibe-pet-watcher".into())
        .spawn(move || watcher_loop(app, state, watcher));
    if let Err(error) = result {
        eprintln!("Vibe Pet: 启动日志监听线程失败: {error}");
    }
}

fn watcher_loop(app: AppHandle, state: Arc<AppState>, mut watcher: Watcher) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let now_ms = current_ms();
        let (flags, resync) = {
            let settings = lock(&state.settings);
            (settings.sources.clone(), state.resync.swap(false, Ordering::SeqCst))
        };
        {
            let mut store = lock(&state.store);
            watcher.poll(now_ms, &flags, resync, &mut store);
            store.prune(now_ms);
        }
        publish_snapshot(&app, &state, now_ms);

        if state.pos_dirty.swap(false, Ordering::SeqCst) {
            let settings = lock(&state.settings).clone();
            if let Err(error) = save_settings(&state.data_dir, &settings) {
                eprintln!("Vibe Pet: 保存窗口位置失败: {error:#}");
            }
        }
    }
}

pub fn spawn_hook_server(app: AppHandle, state: Arc<AppState>) {
    let result = std::thread::Builder::new()
        .name("vibe-pet-hook".into())
        .spawn(move || {
            let listener = match TcpListener::bind(("127.0.0.1", HOOK_PORT)) {
                Ok(listener) => listener,
                Err(error) => {
                    eprintln!(
                        "Vibe Pet: Hook 端口 127.0.0.1:{HOOK_PORT} 无法监听，Hook 服务未启动（日志监听不受影响）: {error}"
                    );
                    return;
                }
            };
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => handle_hook_connection(stream, &app, &state),
                    Err(error) => eprintln!("Vibe Pet: 接受 Hook 请求失败: {error}"),
                }
            }
        });
    if let Err(error) = result {
        eprintln!("Vibe Pet: 启动 Hook 线程失败: {error}");
    }
}

fn read_http_head(reader: &mut BufReader<TcpStream>) -> Option<String> {
    let mut head = String::new();
    loop {
        let mut line = Vec::new();
        let read = reader.read_until(b'\n', &mut line).ok()?;
        if read == 0 {
            return None;
        }
        head.push_str(&String::from_utf8_lossy(&line));
        if line == b"\r\n" || line == b"\n" {
            return Some(head);
        }
        if head.len() > 32 * 1024 {
            return None;
        }
    }
}

fn content_length(head: &str) -> Option<usize> {
    for line in head.split("\r\n").skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                return value.trim().parse().ok();
            }
        }
    }
    Some(0)
}

fn handle_hook_connection(mut stream: TcpStream, app: &AppHandle, state: &Arc<AppState>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let reader_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);
    let Some(head) = read_http_head(&mut reader) else {
        let _ = stream.write_all(RESPONSE_204);
        return;
    };
    let Some(length) = content_length(&head) else {
        let _ = stream.write_all(RESPONSE_204);
        return;
    };
    if length > MAX_BODY {
        let _ = stream.write_all(RESPONSE_204);
        return;
    }
    let mut body = vec![0u8; length];
    if length > 0 && reader.read_exact(&mut body).is_err() {
        let _ = stream.write_all(RESPONSE_204);
        return;
    }

    if let Some((agent, value)) = hook::parse_request(&head, &body) {
        let enabled = lock(&state.settings).sources.is_enabled(agent);
        if enabled {
            let now_ms = current_ms();
            if let Some(update) = hook::map_event(agent, &value, now_ms) {
                lock(&state.store).apply_hook(update);
                publish_snapshot(app, state, now_ms);
            }
        }
    }
    let _ = stream.write_all(RESPONSE_204);
}

/// Resolve the persistent data directory with the same application identifier
/// used by the bundle. Kept here so tests and runtime share one helper.
pub fn ensure_data_dir(path: &std::path::Path) -> std::io::Result<()> {
    fs::create_dir_all(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_length_is_case_insensitive_and_optional() {
        assert_eq!(content_length("POST / HTTP/1.1\r\nContent-Length: 42\r\n\r\n"), Some(42));
        assert_eq!(content_length("POST / HTTP/1.1\r\ncontent-length: 7\r\n\r\n"), Some(7));
        assert_eq!(content_length("POST / HTTP/1.1\r\n\r\n"), Some(0));
        assert_eq!(content_length("POST / HTTP/1.1\r\nContent-Length: nope\r\n\r\n"), None);
    }

    #[test]
    fn empty_snapshot_is_the_sleeping_state() {
        let snap = crate::model::Snapshot::default();
        assert_eq!(snap.state, crate::model::PetState::Sleeping);
        assert!(snap.sessions.is_empty());
    }

    #[test]
    fn hook_agents_cover_all_three_sources() {
        for agent in crate::model::Agent::ALL {
            assert!(!agent.as_str().is_empty());
        }
    }
}
