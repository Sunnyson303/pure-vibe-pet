//! Optional smoke check against whatever real agent logs exist on this machine.
//! Run with `cargo test --test real_logs -- --ignored --nocapture`.

use std::path::PathBuf;
use vibe_pet_lib::settings::SourceFlags;
use vibe_pet_lib::sources::{current_ms, SourceRoots, Watcher};
use vibe_pet_lib::store::Store;

#[test]
#[ignore = "reads the current user's real Claude Code / Codex / SWork logs"]
fn parses_real_local_logs() {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    let roots = SourceRoots::from_home(&home);
    let mut watcher = Watcher::new(roots);
    let mut store = Store::new();
    let now = current_ms();
    watcher.poll(now, &SourceFlags::default(), true, &mut store);
    let snapshot = store.snapshot(now);
    println!(
        "tracked files: {}, parsed sessions: {}, visible sessions: {}",
        watcher.tracked_count(),
        store.len(),
        snapshot.sessions.len()
    );
    for session in &store.snapshot(now).sessions {
        println!(
            "{} {} state={:?} effective={:?} cwd={} title={}",
            session.key, session.agent, session.state, session.effective, session.cwd, session.title
        );
    }
    for session in &snapshot.sessions {
        assert!(session.key.starts_with(&format!("{}:", session.agent.as_str())));
        assert!(!session.id.is_empty());
    }
}
