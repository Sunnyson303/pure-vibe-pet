//! Vibe Pet — a local-only desktop companion for Claude Code, Codex and SWork.

pub mod commands;
pub mod hook;
pub mod model;
pub mod notify;
pub mod pets;
pub mod runtime;
pub mod settings;
pub mod sources;
pub mod store;
pub mod tray;
pub mod window;

use crate::model::Snapshot;
use crate::notify::Notifier;
use crate::settings::{load_settings, save_settings, Settings};
use crate::store::Store;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::menu::CheckMenuItem;
use tauri::{Manager, WindowEvent};

/// Shared runtime state.
///
/// Lock order, when more than one is unavoidable:
/// `publish_gate → settings → store → notifier → last_snapshot`.
/// Prefer cloning a value, dropping its guard and then acquiring the next lock.
/// Every lock goes through [`lock`], which recovers poisoned guards instead of
/// cascading a panic through the watcher, hook server and commands.
pub struct AppState {
    pub settings: Mutex<Settings>,
    pub store: Mutex<Store>,
    pub notifier: Mutex<Notifier>,
    pub last_snapshot: Mutex<Option<Snapshot>>,
    pub publish_gate: Mutex<()>,
    pub tray_visible_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub tray_click_through_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    pub pos_dirty: AtomicBool,
    pub resync: AtomicBool,
    pub initial_resize_keep_top: AtomicBool,
    pub data_dir: PathBuf,
    pub hook_port: u16,
}

impl AppState {
    pub fn new(data_dir: PathBuf, settings: Settings) -> Self {
        Self {
            settings: Mutex::new(settings),
            store: Mutex::new(Store::new()),
            notifier: Mutex::new(Notifier::default()),
            last_snapshot: Mutex::new(None),
            publish_gate: Mutex::new(()),
            tray_visible_item: Mutex::new(None),
            tray_click_through_item: Mutex::new(None),
            pos_dirty: AtomicBool::new(false),
            resync: AtomicBool::new(false),
            initial_resize_keep_top: AtomicBool::new(false),
            data_dir,
            hook_port: hook::HOOK_PORT,
        }
    }
}

/// Acquire a state lock without letting a poisoned sibling panic the app.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::update_settings,
            commands::import_pet,
            commands::delete_pet,
            commands::get_pet_image,
            commands::resize_pet,
            commands::open_settings,
            commands::quit_app,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let data_dir = app.path().app_data_dir()?;
            runtime::ensure_data_dir(&data_dir)?;
            let settings = load_settings(&data_dir);
            let state = Arc::new(AppState::new(data_dir, settings.clone()));
            app.manage(state.clone());

            let pet_window = app
                .get_webview_window("pet")
                .ok_or_else(|| std::io::Error::other("找不到宠物窗口"))?;
            let watcher = runtime::prime_watcher(app.handle(), &state);
            window::fit_initial_size(&pet_window, &settings)?;
            let restored_position = window::position_initial(&pet_window, &settings)?;
            state
                .initial_resize_keep_top
                .store(restored_position, Ordering::SeqCst);
            window::apply_settings(app.handle(), &settings).map_err(std::io::Error::other)?;
            tray::setup(app, &state)?;
            runtime::register_notification_actions(app);
            runtime::spawn_hook_server(app.handle().clone(), state.clone());
            runtime::spawn_watcher(app.handle().clone(), state, watcher);
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == "settings" => {
                api.prevent_close();
                if let Err(error) = window.hide() {
                    eprintln!("Vibe Pet: 隐藏设置窗口失败: {error}");
                }
            }
            WindowEvent::Moved(position) if window.label() == "pet" => {
                if let Some(managed) = window.try_state::<Arc<AppState>>() {
                    let state = managed.inner();
                    let mut settings = lock(&state.settings);
                    let changed = if settings.simple_mode {
                        let width = window
                            .outer_size()
                            .map(|size| size.width as i32)
                            .unwrap_or(0);
                        let island_anchor = [position.x + width / 2, position.y];
                        if settings.island_pos != Some(island_anchor) {
                            settings.island_pos = Some(island_anchor);
                            true
                        } else {
                            false
                        }
                    } else {
                        let next = [position.x, position.y];
                        if settings.pos != Some(next) {
                            settings.pos = Some(next);
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        state.pos_dirty.store(true, Ordering::SeqCst);
                    }
                }
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("failed to build Vibe Pet");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            if let Some(managed) = app_handle.try_state::<Arc<AppState>>() {
                let state = managed.inner();
                let settings = lock(&state.settings).clone();
                if let Err(error) = save_settings(&state.data_dir, &settings) {
                    eprintln!("Vibe Pet: 退出前保存设置失败: {error:#}");
                }
            }
        }
    });
}
