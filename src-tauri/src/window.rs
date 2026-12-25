//! Pet-window positioning, resizing, visibility and settings-window focus.

use crate::settings::Settings;
use tauri::{AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

pub const PET_WIDTH: f64 = 360.0;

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

/// Restore the remembered physical position when it is on a connected screen;
/// otherwise place the pet at the lower-right corner of the primary monitor.
pub fn position_initial(window: &WebviewWindow, settings: &Settings) -> tauri::Result<bool> {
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

/// Start the window at its no-bubble baseline size before restoring position.
/// This keeps saved top-left coordinates stable across launches instead of
/// accumulating offsets from the initial Tauri window height.
pub fn fit_initial_size(window: &WebviewWindow, settings: &Settings) -> tauri::Result<()> {
    let size = settings.pet_size.clamp(64, 320) as f64;
    let width = (size + 60.0).clamp(PET_WIDTH, 600.0);
    let height = size + 24.0;
    window.set_size(LogicalSize::new(width, height))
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

/// Resize while keeping the bottom-center point fixed in physical pixels.
pub fn resize_anchored(
    app: &AppHandle,
    width: f64,
    height: f64,
    keep_top: bool,
) -> Result<(), String> {
    let (width, height) =
        clamp_pet_size(width, height).ok_or_else(|| "窗口尺寸无效".to_string())?;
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
    let x = old_position.x + (old_size.width as i32 - new_size.width as i32) / 2;
    let mut y = if keep_top {
        old_position.y
    } else {
        old_position.y + old_size.height as i32 - new_size.height as i32
    };
    if keep_top {
        if let Ok(Some(monitor)) = window.current_monitor() {
            let bottom = monitor.position().y + monitor.size().height as i32;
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
}
