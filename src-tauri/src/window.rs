//! Pet-window positioning, resizing, visibility and settings-window focus.

use crate::settings::Settings;
use tauri::{AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

pub const PET_WIDTH: f64 = 360.0;
pub const ISLAND_WIDTH: f64 = 176.0;
pub const ISLAND_HEIGHT: f64 = 48.0;
const ISLAND_TOP_MARGIN: f64 = 44.0;

fn monitor_contains_point(monitor: &Monitor, x: i32, y: i32) -> bool {
    let position = monitor.position();
    let size = monitor.size();
    x >= position.x
        && y >= position.y
        && x < position.x.saturating_add(size.width as i32)
        && y < position.y.saturating_add(size.height as i32)
}

fn saved_position_is_visible(window: &WebviewWindow, x: i32, y: i32) -> bool {
    window
        .available_monitors()
        .map(|monitors| monitors.iter().any(|monitor| monitor_contains_point(monitor, x, y)))
        .unwrap_or(false)
}

/// Restore the remembered physical position for the active display mode when it
/// is on a connected screen. Pet mode falls back to the lower-right corner;
/// island mode falls back to top-center, below the menu bar.
pub fn position_initial(window: &WebviewWindow, settings: &Settings) -> tauri::Result<bool> {
    if settings.simple_mode {
        return position_island(window, settings);
    }
    if let Some([x, y]) = settings.pos {
        if saved_position_is_visible(window, x, y) {
            window.set_position(PhysicalPosition::new(x, y))?;
            return Ok(true);
        }
    }
    let monitor = match window.primary_monitor()? {
        Some(monitor) => Some(monitor),
        None => window.current_monitor()?,
    };
    let Some(monitor) = monitor else {
        return Ok(false);
    };
    let position = monitor.position();
    let size = monitor.size();
    let window_size = window.outer_size()?;
    let right_margin = 24i32;
    let bottom_margin = 64i32;
    let x = position.x + size.width as i32 - window_size.width as i32 - right_margin;
    let y = position.y + size.height as i32 - window_size.height as i32 - bottom_margin;
    window.set_position(PhysicalPosition::new(x.max(position.x), y.max(position.y)))?;
    Ok(false)
}

fn position_island(window: &WebviewWindow, settings: &Settings) -> tauri::Result<bool> {
    // island_pos is the physical top-center anchor, so the pill stays centered
    // when its width changes between collapsed and hover-expanded states.
    if let Some([center_x, top]) = settings.island_pos {
        if saved_position_is_visible(window, center_x, top) {
            let window_size = window.outer_size()?;
            window.set_position(PhysicalPosition::new(
                center_x - window_size.width as i32 / 2,
                top,
            ))?;
            return Ok(true);
        }
    }
    let monitor = match window.primary_monitor()? {
        Some(monitor) => Some(monitor),
        None => window.current_monitor()?,
    };
    let Some(monitor) = monitor else {
        return Ok(false);
    };
    let position = monitor.position();
    let size = monitor.size();
    let window_size = window.outer_size()?;
    let scale = window.scale_factor()?;
    let top_margin = (ISLAND_TOP_MARGIN * scale).round() as i32;
    let x = position.x + (size.width as i32 - window_size.width as i32) / 2;
    let y = position.y + top_margin;
    window.set_position(PhysicalPosition::new(x.max(position.x), y.max(position.y)))?;
    Ok(false)
}

/// Start the window at its no-bubble baseline size before restoring position.
/// This keeps saved top-left coordinates stable across launches instead of
/// accumulating offsets from the initial Tauri window height.
pub fn fit_initial_size(window: &WebviewWindow, settings: &Settings) -> tauri::Result<()> {
    if settings.simple_mode {
        return window.set_size(LogicalSize::new(ISLAND_WIDTH, ISLAND_HEIGHT));
    }
    let size = settings.pet_size.clamp(64, 320) as f64;
    let width = (size + 60.0).clamp(PET_WIDTH, 600.0);
    let height = size + 24.0;
    window.set_size(LogicalSize::new(width, height))
}

/// Reposition the shared pet window at the current mode's remembered location.
/// Returns whether a saved position was restored (needed by the first-resize
/// top-anchor rule below).
pub fn reposition_for_mode(app: &AppHandle, settings: &Settings) -> Result<bool, String> {
    let window = app
        .get_webview_window("pet")
        .ok_or_else(|| "找不到宠物窗口".to_string())?;
    fit_initial_size(&window, settings).map_err(|error| error.to_string())?;
    position_initial(&window, settings).map_err(|error| error.to_string())
}

/// Apply user-facing visibility and click-through preferences to the pet window.
pub fn apply_settings(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let window = app
        .get_webview_window("pet")
        .ok_or_else(|| "找不到宠物窗口".to_string())?;
    window
        .set_ignore_cursor_events(settings.click_through)
        .map_err(|error| format!("无法设置点击穿透: {error}"))?;
    if settings.visible {
        window.show().map_err(|error| format!("无法显示宠物: {error}"))?;
    } else {
        window.hide().map_err(|error| format!("无法隐藏宠物: {error}"))?;
    }
    Ok(())
}

pub fn show_settings(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("settings")
        .ok_or_else(|| "找不到设置窗口".to_string())?;
    window.show().map_err(|error| format!("无法显示设置窗口: {error}"))?;
    let _ = window.unminimize();
    window
        .set_focus()
        .map_err(|error| format!("无法聚焦设置窗口: {error}"))?;
    Ok(())
}

pub fn clamp_pet_size(width: f64, height: f64) -> Option<(f64, f64)> {
    if !width.is_finite() || !height.is_finite() {
        return None;
    }
    Some((width.clamp(100.0, 600.0), height.clamp(100.0, 900.0)))
}

pub fn clamp_island_size(width: f64, height: f64) -> Option<(f64, f64)> {
    if !width.is_finite() || !height.is_finite() {
        return None;
    }
    Some((width.clamp(100.0, 600.0), height.clamp(36.0, 900.0)))
}

/// Resize while keeping the bottom-center point fixed in physical pixels.
pub fn resize_anchored(
    app: &AppHandle,
    width: f64,
    height: f64,
    keep_top: bool,
    island: bool,
) -> Result<(), String> {
    let size = if island {
        clamp_island_size(width, height)
    } else {
        clamp_pet_size(width, height)
    };
    let (width, height) = size.ok_or_else(|| "窗口尺寸无效".to_string())?;
    let window = app
        .get_webview_window("pet")
        .ok_or_else(|| "找不到宠物窗口".to_string())?;
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    let old_position = window.outer_position().map_err(|error| error.to_string())?;
    let old_size = window.outer_size().map_err(|error| error.to_string())?;
    let logical = LogicalSize::new(width, height);
    let new_size: PhysicalSize<u32> = logical.to_physical(scale);
    window
        .set_size(logical)
        .map_err(|error| format!("无法调整宠物窗口大小: {error}"))?;
    let mut x = old_position.x + (old_size.width as i32 - new_size.width as i32) / 2;
    let mut y = if keep_top {
        old_position.y
    } else {
        old_position.y + old_size.height as i32 - new_size.height as i32
    };
    if keep_top {
        if let Ok(Some(monitor)) = window.current_monitor() {
            let left = monitor.position().x;
            let bottom = monitor.position().y + monitor.size().height as i32;
            let right = left + monitor.size().width as i32;
            let max_x = right - new_size.width as i32;
            x = x.clamp(left, max_x.max(left));
            y = y.max(monitor.position().y);
            let max_y = bottom - new_size.height as i32;
            if y > max_y {
                y = max_y;
            }
        }
    }
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|error| format!("无法调整宠物窗口位置: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_sizes_are_clamped_to_contract_bounds() {
        assert_eq!(clamp_pet_size(10.0, 10.0), Some((100.0, 100.0)));
        assert_eq!(clamp_pet_size(999.0, 1500.0), Some((600.0, 900.0)));
        assert_eq!(clamp_pet_size(360.0, 240.0), Some((360.0, 240.0)));
    }

    #[test]
    fn non_finite_resize_values_are_rejected() {
        assert_eq!(clamp_pet_size(f64::NAN, 200.0), None);
        assert_eq!(clamp_pet_size(300.0, f64::INFINITY), None);
    }

    #[test]
    fn island_sizes_may_be_short_but_keep_safe_bounds() {
        assert_eq!(clamp_island_size(176.0, 48.0), Some((176.0, 48.0)));
        assert_eq!(clamp_island_size(20.0, 10.0), Some((100.0, 36.0)));
        assert_eq!(clamp_island_size(800.0, 1200.0), Some((600.0, 900.0)));
        assert_eq!(clamp_island_size(f64::NAN, 50.0), None);
    }
}
