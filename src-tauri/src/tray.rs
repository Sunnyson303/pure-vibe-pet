//! Menu-bar icon and its show/hide, settings, click-through and quit actions.

use crate::commands;
use crate::settings::{save_settings, Settings};
use crate::window;
use crate::{lock, AppState};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager};

pub const TRAY_ID: &str = "vibe-pet-tray";

pub fn setup(app: &App, state: &Arc<AppState>) -> tauri::Result<()> {
    let settings = lock(&state.settings).clone();
    let visible = CheckMenuItem::with_id(
        app,
        "visible",
        "显示宠物",
        true,
        settings.visible,
        None::<&str>,
    )?;
    let settings_item =
        MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
    let click_through = CheckMenuItem::with_id(
        app,
        "click-through",
        "点击穿透",
        true,
        settings.click_through,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "退出 Vibe Pet", true, None::<&str>)?;
    let first_separator = PredefinedMenuItem::separator(app)?;
    let second_separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &visible,
            &settings_item,
            &first_separator,
            &click_through,
            &second_separator,
            &quit,
        ],
    )?;
    *lock(&state.tray_visible_item) = Some(visible);
    *lock(&state.tray_click_through_item) = Some(click_through);

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Vibe Pet")
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id().as_ref());
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn sync_menu(app: &AppHandle, settings: &Settings) {
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        if let Some(item) = lock(&state.tray_visible_item).as_ref() {
            if let Err(error) = item.set_checked(settings.visible) {
                eprintln!("Vibe Pet: 同步托盘显示状态失败: {error}");
            }
        }
        if let Some(item) = lock(&state.tray_click_through_item).as_ref() {
            if let Err(error) = item.set_checked(settings.click_through) {
                eprintln!("Vibe Pet: 同步托盘点击穿透状态失败: {error}");
            }
        }
    }
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    let Some(managed) = app.try_state::<Arc<AppState>>() else {
        return;
    };
    let state = managed.inner().clone();
    match id {
        "visible" => {
            if let Err(error) = commands::toggle_pet_visible(app, &state) {
                eprintln!("Vibe Pet: 切换宠物显示失败: {error}");
            }
        }
        "settings" => {
            if let Err(error) = window::show_settings(app) {
                eprintln!("Vibe Pet: 打开设置失败: {error}");
            }
        }
        "click-through" => {
            if let Err(error) = commands::toggle_click_through(app, &state) {
                eprintln!("Vibe Pet: 切换点击穿透失败: {error}");
            }
        }
        "quit" => {
            let settings = lock(&state.settings).clone();
            if let Err(error) = save_settings(&state.data_dir, &settings) {
                eprintln!("Vibe Pet: 退出前保存设置失败: {error:#}");
            }
            app.exit(0);
        }
        _ => {}
    }
}
