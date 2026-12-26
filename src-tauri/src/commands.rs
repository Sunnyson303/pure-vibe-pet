//! Tauri commands invoked by the two native windows.

use crate::model::Agent;
use crate::pets;
use crate::runtime::publish_snapshot;
use crate::settings::{save_settings, Settings};
use crate::sources::current_ms;
use crate::tray;
use crate::window;
use crate::{lock, AppState};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
pub struct StatePayload {
    pub settings: Settings,
    pub snapshot: crate::model::Snapshot,
    pub hook_port: u16,
    pub version: &'static str,
}

#[tauri::command]
pub fn get_state(state: State<'_, Arc<AppState>>) -> StatePayload {
    let snapshot = lock(&state.store).snapshot(current_ms());
    StatePayload {
        settings: lock(&state.settings).clone(),
        snapshot,
        hook_port: state.hook_port,
        version: env!("CARGO_PKG_VERSION"),
    }
}

fn save_or_error(state: &AppState, settings: &Settings) -> Result<(), String> {
    save_settings(&state.data_dir, settings).map_err(|error| format!("保存设置失败: {error:#}"))
}

fn broadcast_settings(app: &AppHandle, settings: &Settings) {
    if let Err(error) = app.emit("settings", settings) {
        eprintln!("Vibe Pet: 发送设置事件失败: {error}");
    }
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    new: Settings,
) -> Result<(), String> {
    let state = state.inner().clone();
    let now_ms = current_ms();
    let (next, sources_changed, mode_changed, disabled) = {
        let mut current = lock(&state.settings);
        let mut next = new;
        next.sanitize();
        // The frontend may send a stale position; only backend window events own it.
        next.pos = current.pos;
        next.island_pos = current.island_pos;
        let mode_changed = next.simple_mode != current.simple_mode;
        let sources_changed = next.sources != current.sources;
        let disabled: Vec<Agent> = Agent::ALL
            .into_iter()
            .filter(|agent| !next.sources.is_enabled(*agent))
            .collect();
        *current = next.clone();
        (next, sources_changed, mode_changed, disabled)
    };
    if sources_changed {
        state.resync.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    if !disabled.is_empty() {
        let mut store = lock(&state.store);
        for agent in disabled {
            store.drop_agent(agent);
        }
    }
    save_or_error(&state, &next)?;
    if mode_changed {
        match window::reposition_for_mode(&app, &next) {
            Ok(restored) => state
                .initial_resize_keep_top
                .store(restored, std::sync::atomic::Ordering::SeqCst),
            Err(error) => eprintln!("Vibe Pet: 切换简易模式时调整窗口失败: {error}"),
        }
    }
    if let Err(error) = window::apply_settings(&app, &next) {
        eprintln!("Vibe Pet: 应用设置失败: {error}");
    }
    tray::sync_menu(&app, &next);
    broadcast_settings(&app, &next);
    publish_snapshot(&app, &state, now_ms);
    Ok(())
}

#[tauri::command]
pub fn import_pet(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    data_base64: String,
    file_name: String,
    name: String,
    remove_bg: bool,
) -> Result<Settings, String> {
    let state = state.inner().clone();
    let (pet, _bytes) = pets::import_pet(
        &state.data_dir,
        &data_base64,
        &file_name,
        &name,
        remove_bg,
    )
    .map_err(|error| format!("{error:#}"))?;

    let updated = {
        let mut settings = lock(&state.settings);
        settings.pets.push(pet.clone());
        settings.active_pet = pet.id.clone();
        settings.sanitize();
        save_or_error(&state, &settings)?;
        settings.clone()
    };
    broadcast_settings(&app, &updated);
    Ok(updated)
}

#[tauri::command]
pub fn delete_pet(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    if crate::settings::BUILTIN_PETS.contains(&id.as_str()) {
        return Err("内置形象不能删除".to_string());
    }
    if !pets::is_safe_pet_id(&id) {
        return Err("无效的宠物 id".to_string());
    }
    let state = state.inner().clone();
    let updated = {
        let mut settings = lock(&state.settings);
        let Some(index) = settings.pets.iter().position(|pet| pet.id == id) else {
            return Err("宠物不存在".to_string());
        };
        settings.pets.remove(index);
        settings.sanitize();
        pets::delete_pet_files(&state.data_dir, &id).map_err(|error| format!("{error:#}"))?;
        save_or_error(&state, &settings)?;
        settings.clone()
    };
    broadcast_settings(&app, &updated);
    Ok(())
}

#[tauri::command]
pub fn get_pet_image(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<String, String> {
    if !pets::is_safe_pet_id(&id) {
        return Err("无效的宠物 id".to_string());
    }
    let ext = {
        let settings = lock(&state.settings);
        let pet = settings
            .pets
            .iter()
            .find(|pet| pet.id == id)
            .ok_or_else(|| "宠物不存在".to_string())?;
        pet.ext.clone()
    };
    pets::image_data_url(&state.data_dir, &id, &ext).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub fn resize_pet(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let keep_top = state
        .initial_resize_keep_top
        .swap(false, std::sync::atomic::Ordering::SeqCst);
    let simple_mode = lock(&state.settings).simple_mode;
    window::resize_anchored(&app, width, height, keep_top || simple_mode, simple_mode)
}

#[tauri::command]
pub fn open_settings(app: AppHandle) -> Result<(), String> {
    window::show_settings(&app)
}

#[tauri::command]
pub fn quit_app(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let settings = lock(&state.settings).clone();
    if let Err(error) = save_settings(&state.data_dir, &settings) {
        eprintln!("Vibe Pet: 退出前保存设置失败: {error:#}");
    }
    app.exit(0);
    Ok(())
}

fn update_ui_preference(
    app: &AppHandle,
    state: &Arc<AppState>,
    mutate: impl FnOnce(&mut Settings),
) -> Result<(), String> {
    let updated = {
        let mut settings = lock(&state.settings);
        mutate(&mut settings);
        settings.sanitize();
        save_or_error(state, &settings)?;
        settings.clone()
    };
    window::apply_settings(app, &updated)?;
    tray::sync_menu(app, &updated);
    broadcast_settings(app, &updated);
    Ok(())
}

pub fn toggle_pet_visible(app: &AppHandle, state: &Arc<AppState>) -> Result<(), String> {
    let target = !lock(&state.settings).visible;
    update_ui_preference(app, state, |settings| settings.visible = target)
}

pub fn toggle_click_through(app: &AppHandle, state: &Arc<AppState>) -> Result<(), String> {
    let target = !lock(&state.settings).click_through;
    update_ui_preference(app, state, |settings| settings.click_through = target)
}
