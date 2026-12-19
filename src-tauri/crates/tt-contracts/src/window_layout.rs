//! Native window coordinates are physical pixels; CSS coordinates divide by scale.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInsets {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSnapshot {
    pub revision: u64,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub insets: WindowInsets,
    /// Present while the host draws the page's top-level drawers in a system bar region.
    pub drawer_bar: Option<DrawerBar>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawerBar {
    pub edge: DrawerBarEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawerBarEdge {
    Left,
    Right,
    Top,
}

/// A top-level drawer as the page presents it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawerBarItem {
    pub id: String,
    pub title: String,
    pub open: bool,
    pub mark: Option<DrawerBarMark>,
}

/// A state the page shows on the drawer's icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawerBarMark {
    /// The drawer needs the user, such as when the API is disconnected.
    Alert,
    /// Work started from the drawer is running.
    Working,
    /// The drawer holds a result the user has not seen.
    Unread,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowBackdropRequest {
    pub window_revision: u64,
    pub color: [u8; 3],
    /// Omitted for a color-only update; a null resource_path explicitly clears wallpaper.
    pub wallpaper: Option<WindowWallpaper>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowWallpaper {
    /// A browser resource path, never a filesystem path or a remote URL.
    pub resource_path: Option<String>,
    pub size: String,
    pub position: String,
}

/// A single clickable extension action mirrored from `#extensionsMenu` into the native iOS menu.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeWandMenuItem {
    pub id: String,
    pub title: String,
    pub icon_hint: Option<String>,
}

/// A single Quick Reply / extension bar button mirrored into the native iOS Liquid Glass QR strip.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeQrItem {
    pub id: String,
    pub label: String,
    pub icon_hint: Option<String>,
}

/// State synchronized from the web chat input to the native iOS Liquid Glass input island.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeInputBarState {
    /// When `Some`, updates the native text view if different from its current text.
    pub text: Option<String>,
    pub placeholder: String,
    pub generating: bool,
    pub visible: bool,
    #[serde(default)]
    pub hide_top_bar: bool,
    #[serde(default)]
    pub wand_items: Vec<NativeWandMenuItem>,
    #[serde(default)]
    pub qr_items: Vec<NativeQrItem>,
}

fn default_bottom_side_margin() -> f64 {
    36.0
}

/// Customizable layout metrics for the native iOS Liquid Glass bars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiquidGlassStyleConfig {
    /// One of `"standard"`, `"collapsible"`, or `"all"`.
    pub top_bar_mode: String,
    /// Horizontal outer margin in points for top bar (and bottom bar while keyboard is open).
    pub side_margin: f64,
    /// Resting horizontal outer margin in points for bottom capsule and QR strip.
    #[serde(default = "default_bottom_side_margin")]
    pub bottom_side_margin: f64,
    /// Resting distance (pt) from screen bottom edge to bottom capsule when keyboard is hidden.
    pub resting_bottom: f64,
    /// Maximum corner radius (pt) for the bottom input capsule.
    pub bottom_radius: f64,
}
