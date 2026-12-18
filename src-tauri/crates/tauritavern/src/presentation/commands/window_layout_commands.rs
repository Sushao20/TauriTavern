use crate::{
    platform::{viewport_capture, window_layout},
    presentation::errors::CommandError,
};
use tauri::AppHandle;
use tt_contracts::window_layout::{
    DrawerBarItem, LiquidGlassStyleConfig, NativeInputBarState, WindowBackdropRequest,
    WindowSnapshot,
};

#[tauri::command]
pub async fn get_window_snapshot(app: AppHandle) -> Result<Option<WindowSnapshot>, CommandError> {
    window_layout::snapshot(&app).await.map_err(Into::into)
}

#[tauri::command]
pub async fn set_drawer_bar_items(
    app: AppHandle,
    items: Vec<DrawerBarItem>,
) -> Result<(), CommandError> {
    window_layout::set_drawer_bar_items(&app, items)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_input_bar_state(
    app: AppHandle,
    state: NativeInputBarState,
) -> Result<(), CommandError> {
    window_layout::set_input_bar_state(&app, state)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_liquid_glass_enabled(app: AppHandle) -> Result<Option<bool>, CommandError> {
    window_layout::get_liquid_glass_enabled(&app)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_liquid_glass_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<bool, CommandError> {
    window_layout::set_liquid_glass_enabled(&app, enabled)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_liquid_glass_style(
    app: AppHandle,
) -> Result<Option<LiquidGlassStyleConfig>, CommandError> {
    window_layout::get_liquid_glass_style(&app)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_liquid_glass_style(
    app: AppHandle,
    style: LiquidGlassStyleConfig,
) -> Result<Option<LiquidGlassStyleConfig>, CommandError> {
    window_layout::set_liquid_glass_style(&app, style)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn reset_top_bar_order(app: AppHandle) -> Result<(), CommandError> {
    window_layout::reset_top_bar_order(&app)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn capture_content_viewport(
    webview: tauri::Webview,
) -> Result<tauri::ipc::Response, CommandError> {
    viewport_capture::capture_png(&webview)
        .await
        .map(tauri::ipc::Response::new)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_window_backdrop(
    app: AppHandle,
    request: WindowBackdropRequest,
) -> Result<(), CommandError> {
    // Publication errors reach the caller; wallpaper failure leaves the accepted native color.
    window_layout::set_backdrop(&app, request)
        .await
        .map_err(Into::into)
}
