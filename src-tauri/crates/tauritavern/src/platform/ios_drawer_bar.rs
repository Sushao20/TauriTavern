//! The page's top-level drawers as native Liquid Glass buttons (iOS 26.0+) and system bar regions (iOS 27.1+).
use std::collections::HashSet;
use std::f64::consts::PI;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, ProtocolObject};
use objc2::{
    AnyThread, ClassType, MainThreadMarker, MainThreadOnly, Message, available, class,
    define_class, msg_send, sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGLineCap, CGLineJoin};
use objc2_foundation::{NSArray, NSInteger, NSObjectProtocol, NSString, NSUserDefaults};
use objc2_ui_kit::{
    NSLayoutConstraint, NSObjectUIAccessibility, UIAction, UIBackgroundConfiguration, UIBezierPath,
    UIButton, UIButtonConfiguration, UIButtonConfigurationCornerStyle, UIColor,
    UIContextMenuConfigurationElementOrder, UIControlEvents, UICornerConfiguration,
    UIGestureRecognizerState, UIGlassContainerEffect, UIGlassEffect, UIGlassEffectStyle,
    UIGraphicsImageRenderer, UIGraphicsImageRendererContext, UIGraphicsImageRendererFormat,
    UIImage, UIImageRenderingMode, UIImageSymbolConfiguration, UIImageSymbolWeight, UIImageView,
    UILargeContentViewerInteraction, UILayoutConstraintAxis, UILayoutPriorityDefaultHigh,
    UILayoutPriorityRequired, UILongPressGestureRecognizer, UIMenu, UIMenuElement, UIMenuElementAttributes,
    UIMenuElementState, UIMenuOptions, UIRectEdge, UISelectionFeedbackGenerator, UIStackView,
    UIStackViewAlignment, UIStackViewDistribution, UIStatusBarStyle, UITraitEnvironment,
    UIUserInterfaceStyle, UIView, UIViewAnimationOptions, UIViewLayoutRegion, UIVisualEffectView,
};
use tauri::WebviewWindow;
use tt_contracts::window_layout::{DrawerBarEdge, DrawerBarItem, DrawerBarMark};
use tt_domain::errors::DomainError;

const BAR_EXTENT: f64 = 56.0;
const BUTTON_LENGTH: f64 = 44.0;
const CAPSULE_PADDING: f64 = 6.0;
const FLOATING_BAR_HEIGHT: f64 = 52.0;
const FLOATING_TOP_GAP: f64 = 6.0;
const ISLAND_SPACING: f64 = 10.0;
const SYMBOL_POINT_SIZE: f64 = 18.5;
const DOT_POINT_SIZE: f64 = 7.0;
/// Puts the dot on the glyph's top trailing corner, where the page draws its badge.
const DOT_OFFSET: f64 = 11.0;
const VERTICAL_BAR_EDGE_UNSPECIFIED: NSInteger = 0;

const MAX_PINNED_BUTTONS: usize = 7;
const COLLAPSIBLE_MAX_PINNED_BUTTONS: usize = MAX_PINNED_BUTTONS - 1;
const COLLAPSE_BTN_WIDTH: f64 = 40.0;
const COMPACT_SLOT_WIDTH: f64 = 44.0;
const CUSTOMIZE_MENU_ID: &str = "tt.ios.drawer_bar.customize";
const ORDER_MENU_ID: &str = "tt.ios.drawer_bar.order";
const ORDER_MENU_ITEM_PREFIX: &str = "tt.ios.drawer_bar.order.item:";
const PINNED_IDS_PREF_KEY: &str = "tt.ios.drawer_bar.pinned_ids";
const TOP_BAR_MODE_PREF_KEY: &str = "tt.ios.drawer_bar.mode";
const COLLAPSIBLE_MODE_PREF_KEY: &str = "tt.ios.drawer_bar.collapsible_mode";
const LIQUID_GLASS_DISABLED_PREF_KEY: &str = "tt.ios.liquid_glass.disabled";
/// Matches stock SillyTavern left-to-right top bar order (`src/index.html`).
const DEFAULT_PINNED_IDS: [&str; 6] = [
    "ai-config-button",
    "sys-settings-button",
    "WI-SP-button",
    "user-settings-button",
    "extensions-settings-button",
    "rightNavHolder",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TopBarMode {
    Standard,
    Collapsible,
    AllExpanded,
}

impl TopBarMode {
    pub(super) fn from_str(raw: &str) -> Self {
        match raw.trim() {
            "collapsible" => Self::Collapsible,
            "all" | "all_expanded" => Self::AllExpanded,
            _ => Self::Standard,
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Collapsible => "collapsible",
            Self::AllExpanded => "all",
        }
    }
}

pub(super) fn get_top_bar_mode() -> TopBarMode {
    let defaults = NSUserDefaults::standardUserDefaults();
    let mode_key = NSString::from_str(TOP_BAR_MODE_PREF_KEY);
    if let Some(raw) = defaults.stringForKey(&mode_key) {
        return TopBarMode::from_str(&raw.to_string());
    }
    if defaults.boolForKey(&NSString::from_str(COLLAPSIBLE_MODE_PREF_KEY)) {
        TopBarMode::Collapsible
    } else {
        TopBarMode::Standard
    }
}

pub(super) fn set_top_bar_mode(mode: TopBarMode) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let mode_key = NSString::from_str(TOP_BAR_MODE_PREF_KEY);
    let ns_val = NSString::from_str(mode.as_str());
    let obj: &AnyObject = unsafe { &*((&*ns_val as *const NSString).cast::<AnyObject>()) };
    unsafe {
        defaults.setObject_forKey(Some(obj), &mode_key);
    }
    defaults.setBool_forKey(
        mode == TopBarMode::Collapsible,
        &NSString::from_str(COLLAPSIBLE_MODE_PREF_KEY),
    );
}

fn effective_max_pinned() -> usize {
    match get_top_bar_mode() {
        TopBarMode::Collapsible => COLLAPSIBLE_MAX_PINNED_BUTTONS,
        TopBarMode::Standard | TopBarMode::AllExpanded => MAX_PINNED_BUTTONS,
    }
}

pub(super) fn is_liquid_glass_supported() -> bool {
    available!(ios = 26.0)
}

pub(super) fn is_liquid_glass_enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    !defaults.boolForKey(&NSString::from_str(LIQUID_GLASS_DISABLED_PREF_KEY))
}

pub(super) fn set_liquid_glass_enabled(enabled: bool) {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults.setBool_forKey(!enabled, &NSString::from_str(LIQUID_GLASS_DISABLED_PREF_KEY));
}

/// A bar region the system lays out beside the content, or a floating iOS 26+ Liquid Glass bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SystemBar {
    pub edge: DrawerBarEdge,
    pub floating: bool,
}

impl SystemBar {
    /// Where the host draws the drawers: the system's vertical/top bar region on iOS 27.1+,
    /// or a floating top Liquid Glass dual-island bar on iOS 26.0+.
    pub fn hosting_drawers(host: &UIView) -> Option<Self> {
        if !is_liquid_glass_enabled() {
            return None;
        }
        if available!(ios = 27.1) {
            if let Some(bar) =
                Self::vertical(host).or_else(|| Self::beside_content(host, DrawerBarEdge::Top))
            {
                return Some(bar);
            }
        }
        if available!(ios = 26.0) {
            return Some(Self {
                edge: DrawerBarEdge::Top,
                floating: true,
            });
        }
        None
    }

    /// UIKit reports whether this layout uses a vertical bar; geometry finds its side, because
    /// `verticalBarEdge` is leading or trailing and trails the safe area while rotating.
    fn vertical(host: &UIView) -> Option<Self> {
        let edge: NSInteger = unsafe { msg_send![&*host.traitCollection(), verticalBarEdge] };
        if edge == VERTICAL_BAR_EDGE_UNSPECIFIED {
            return None;
        }
        [DrawerBarEdge::Left, DrawerBarEdge::Right]
            .into_iter()
            .find_map(|edge| Self::beside_content(host, edge))
    }

    /// The bar region on `edge`, when the system lays it out inside that edge's safe-area inset.
    fn beside_content(host: &UIView, edge: DrawerBarEdge) -> Option<Self> {
        let bar = Self {
            edge,
            floating: false,
        };
        let size = host.bounds().size;
        let safe = host.safeAreaInsets();
        let region = host.edgeInsetsForLayoutRegion(&bar.region());
        let (left, right) = (region.left, size.width - region.right);
        let (top, bottom) = (region.top, size.height - region.bottom);
        let inside_inset = match edge {
            DrawerBarEdge::Left => right <= safe.left,
            DrawerBarEdge::Right => left >= size.width - safe.right,
            DrawerBarEdge::Top => bottom <= safe.top,
        };
        (left < right && top < bottom && inside_inset).then_some(bar)
    }

    fn region(&self) -> Retained<UIViewLayoutRegion> {
        let edge = match self.edge {
            DrawerBarEdge::Left => UIRectEdge::Left,
            DrawerBarEdge::Right => UIRectEdge::Right,
            DrawerBarEdge::Top => UIRectEdge::Top,
        };
        unsafe {
            msg_send![UIViewLayoutRegion::class(), layoutRegionForBarOnEdge: edge, extent: BAR_EXTENT]
        }
    }

    fn axis(&self) -> UILayoutConstraintAxis {
        match self.edge {
            DrawerBarEdge::Top => UILayoutConstraintAxis::Horizontal,
            DrawerBarEdge::Left | DrawerBarEdge::Right => UILayoutConstraintAxis::Vertical,
        }
    }
}

pub(super) struct BarItem {
    item: DrawerBarItem,
    image: Retained<UIImage>,
    /// The page's badge dot, shown for working and unread marks.
    dot: Option<Retained<UIImage>>,
}

pub(super) fn resolve_items(items: Vec<DrawerBarItem>) -> Result<Vec<BarItem>, DomainError> {
    items
        .into_iter()
        .map(|item| {
            let image = drawer_image(&item.id)?;
            let dot = match item.mark {
                Some(DrawerBarMark::Working | DrawerBarMark::Unread | DrawerBarMark::Alert) => {
                    Some(system_image("circle.fill")?)
                }
                None => None,
            };
            Ok(BarItem { item, image, dot })
        })
        .collect()
}

fn system_image(name: &str) -> Result<Retained<UIImage>, DomainError> {
    UIImage::systemImageNamed(&NSString::from_str(name))
        .ok_or_else(|| DomainError::InternalError(format!("SF Symbol {name} is unavailable")))
}

fn symbol_name(drawer_id: &str) -> &'static str {
    match drawer_id {
        "ai-config-button" => "slider.horizontal.3",
        "advanced-formatting-button" => "textformat",
        "user-settings-button" => "person.badge.gearshape",
        "backgrounds-button" => "photo",
        "persona-management-button" => "face.smiling",
        "rightNavHolder" => "person.text.rectangle",
        // Drawers added by extensions have no native symbol.
        _ => "square.grid.2x2",
    }
}

fn drawer_image(drawer_id: &str) -> Result<Retained<UIImage>, DomainError> {
    match drawer_id {
        "sys-settings-button" => Ok(render_vertical_plug_icon()),
        "WI-SP-button" => Ok(render_world_book_icon()),
        "extensions-settings-button" => Ok(render_cubes_icon()),
        _ => system_image(symbol_name(drawer_id)),
    }
}

fn render_template_icon(draw: impl Fn() + 'static) -> Retained<UIImage> {
    let format = UIGraphicsImageRendererFormat::preferredFormat();
    format.setOpaque(false);
    let renderer = UIGraphicsImageRenderer::initWithSize_format(
        UIGraphicsImageRenderer::alloc(),
        CGSize::new(24.0, 24.0),
        &format,
    );
    let block: RcBlock<dyn Fn(NonNull<UIGraphicsImageRendererContext>)> =
        RcBlock::new(move |_ctx: NonNull<UIGraphicsImageRendererContext>| {
            UIColor::blackColor().setStroke();
            UIColor::blackColor().setFill();
            draw();
        });
    let image = unsafe { renderer.imageWithActions(RcBlock::as_ptr(&block)) };
    image.imageWithRenderingMode(UIImageRenderingMode::AlwaysTemplate)
}

fn render_vertical_plug_icon() -> Retained<UIImage> {
    render_template_icon(|| {
        let prongs = UIBezierPath::bezierPath();
        prongs.setLineWidth(1.9);
        prongs.setLineCapStyle(CGLineCap::Round);
        prongs.moveToPoint(CGPoint::new(8.4, 2.0));
        prongs.addLineToPoint(CGPoint::new(8.4, 7.2));
        prongs.moveToPoint(CGPoint::new(15.6, 2.0));
        prongs.addLineToPoint(CGPoint::new(15.6, 7.2));
        prongs.moveToPoint(CGPoint::new(5.0, 7.2));
        prongs.addLineToPoint(CGPoint::new(19.0, 7.2));
        prongs.stroke();

        let body = UIBezierPath::bezierPath();
        body.setLineWidth(1.9);
        body.setLineCapStyle(CGLineCap::Round);
        body.setLineJoinStyle(CGLineJoin::Round);
        body.moveToPoint(CGPoint::new(6.0, 7.2));
        body.addLineToPoint(CGPoint::new(6.0, 11.4));
        body.addArcWithCenter_radius_startAngle_endAngle_clockwise(
            CGPoint::new(12.0, 11.4),
            6.0,
            PI,
            0.0,
            false,
        );
        body.addLineToPoint(CGPoint::new(18.0, 7.2));
        body.closePath();
        body.stroke();

        let cord = UIBezierPath::bezierPath();
        cord.setLineWidth(1.9);
        cord.setLineCapStyle(CGLineCap::Round);
        cord.moveToPoint(CGPoint::new(12.0, 17.4));
        cord.addLineToPoint(CGPoint::new(12.0, 22.2));
        cord.stroke();
    })
}

fn render_world_book_icon() -> Retained<UIImage> {
    render_template_icon(|| {
        let cover = UIBezierPath::bezierPathWithRoundedRect_cornerRadius(
            CGRect::new(CGPoint::new(3.8, 2.0), CGSize::new(16.4, 20.0)),
            2.8,
        );
        cover.setLineWidth(1.85);
        cover.stroke();

        let pages = UIBezierPath::bezierPath();
        pages.setLineWidth(1.65);
        pages.setLineCapStyle(CGLineCap::Round);
        pages.moveToPoint(CGPoint::new(4.0, 18.2));
        pages.addLineToPoint(CGPoint::new(20.0, 18.2));
        pages.stroke();

        let globe = UIBezierPath::bezierPathWithOvalInRect(CGRect::new(
            CGPoint::new(7.4, 5.4),
            CGSize::new(9.2, 9.2),
        ));
        globe.setLineWidth(1.35);
        globe.stroke();

        let meridian = UIBezierPath::bezierPathWithOvalInRect(CGRect::new(
            CGPoint::new(9.8, 5.4),
            CGSize::new(4.4, 9.2),
        ));
        meridian.setLineWidth(1.2);
        meridian.stroke();

        let equator = UIBezierPath::bezierPath();
        equator.setLineWidth(1.2);
        equator.moveToPoint(CGPoint::new(7.4, 10.0));
        equator.addLineToPoint(CGPoint::new(16.6, 10.0));
        equator.stroke();
    })
}

fn draw_iso_cube(cx: f64, cy: f64, r: f64) {
    let dx = r * 0.866_025_4;
    let dy = r * 0.5;
    let path = UIBezierPath::bezierPath();
    path.setLineWidth(1.5);
    path.setLineCapStyle(CGLineCap::Round);
    path.setLineJoinStyle(CGLineJoin::Round);

    path.moveToPoint(CGPoint::new(cx, cy - r));
    path.addLineToPoint(CGPoint::new(cx + dx, cy - dy));
    path.addLineToPoint(CGPoint::new(cx + dx, cy + dy));
    path.addLineToPoint(CGPoint::new(cx, cy + r));
    path.addLineToPoint(CGPoint::new(cx - dx, cy + dy));
    path.addLineToPoint(CGPoint::new(cx - dx, cy - dy));
    path.closePath();

    path.moveToPoint(CGPoint::new(cx, cy));
    path.addLineToPoint(CGPoint::new(cx - dx, cy - dy));
    path.moveToPoint(CGPoint::new(cx, cy));
    path.addLineToPoint(CGPoint::new(cx + dx, cy - dy));
    path.moveToPoint(CGPoint::new(cx, cy));
    path.addLineToPoint(CGPoint::new(cx, cy + r));
    path.stroke();
}

fn render_cubes_icon() -> Retained<UIImage> {
    render_template_icon(|| {
        draw_iso_cube(12.0, 6.7, 4.7);
        draw_iso_cube(7.3, 15.0, 4.7);
        draw_iso_cube(16.7, 15.0, 4.7);
    })
}

fn render_collapse_menu_icon() -> Retained<UIImage> {
    render_template_icon(|| {
        let lines = UIBezierPath::bezierPath();
        lines.setLineWidth(1.95);
        lines.setLineCapStyle(CGLineCap::Round);
        lines.moveToPoint(CGPoint::new(5.0, 9.2));
        lines.addLineToPoint(CGPoint::new(19.0, 9.2));
        lines.moveToPoint(CGPoint::new(5.0, 14.8));
        lines.addLineToPoint(CGPoint::new(14.0, 14.8));
        lines.stroke();
    })
}

fn display_title(item: &DrawerBarItem) -> &str {
    let trimmed = item.title.trim();
    if trimmed.is_empty() {
        return match item.id.as_str() {
            "ai-config-button" => "AI响应配置",
            "sys-settings-button" => "API连接",
            "advanced-formatting-button" => "AI回复格式化",
            "WI-SP-button" => "世界信息",
            "user-settings-button" => "用户设置",
            "backgrounds-button" => "更改背景图片",
            "extensions-settings-button" => "扩展",
            "persona-management-button" => "用户设定管理",
            "rightNavHolder" => "角色管理",
            _ => "扩展功能",
        };
    }
    match trimmed {
        "AI Response Configuration" => "AI响应配置",
        "API Connections" => "API连接",
        "AI Response Formatting" => "AI回复格式化",
        "World Info" => "世界信息",
        "User Settings" => "用户设置",
        "Change Background Image" => "更改背景图片",
        "Extensions" => "扩展",
        "Persona Management" => "用户设定管理",
        "Character Management" => "角色管理",
        _ => trimmed,
    }
}

fn drawer_group(drawer_id: &str) -> &'static str {
    match drawer_id {
        "persona-management-button" | "backgrounds-button" => "外观与人设",
        "ai-config-button"
        | "sys-settings-button"
        | "advanced-formatting-button"
        | "user-settings-button" => "连接与系统",
        "WI-SP-button" | "extensions-settings-button" | "rightNavHolder" => "核心创作",
        _ => "扩展动态项",
    }
}

fn load_pinned_ids() -> Vec<String> {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PINNED_IDS_PREF_KEY);
    if let Some(raw) = defaults.stringForKey(&key) {
        let mut parsed = Vec::new();
        for part in raw.to_string().split(',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() && !parsed.iter().any(|existing| existing == trimmed) {
                parsed.push(trimmed.to_owned());
                if parsed.len() >= MAX_PINNED_BUTTONS {
                    break;
                }
            }
        }
        if !parsed.is_empty() {
            return parsed;
        }
    }
    DEFAULT_PINNED_IDS.iter().map(|id| (*id).to_owned()).collect()
}

fn save_pinned_ids(ids: &[String]) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PINNED_IDS_PREF_KEY);
    let joined = ids.join(",");
    let ns_val = NSString::from_str(&joined);
    let obj: &AnyObject = unsafe { &*((&*ns_val as *const NSString).cast::<AnyObject>()) };
    unsafe {
        defaults.setObject_forKey(Some(obj), &key);
    }
}

pub(super) fn toggle_pinned_id(id: &str) {
    let mut ids = load_pinned_ids();
    let max_pinned = effective_max_pinned();
    if let Some(pos) = ids.iter().position(|existing| existing == id) {
        if ids.len() > 1 {
            ids.remove(pos);
            save_pinned_ids(&ids);
        }
    } else if ids.len() < max_pinned {
        ids.push(id.to_owned());
        save_pinned_ids(&ids);
    }
}

pub(super) fn move_pinned_id(items: &[BarItem], id: &str, delta: isize) {
    let (pinned, _) = partition_items(items);
    let mut ids: Vec<String> = pinned.iter().map(|entry| entry.item.id.clone()).collect();
    let Some(pos) = ids.iter().position(|existing| existing == id) else {
        return;
    };
    let target = if delta <= -100 {
        0
    } else {
        (pos as isize + delta).clamp(0, ids.len().saturating_sub(1) as isize) as usize
    };
    if target == pos {
        return;
    }
    let moved = ids.remove(pos);
    ids.insert(target, moved);
    save_pinned_ids(&ids);
}

pub(super) fn reset_pinned_ids() {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PINNED_IDS_PREF_KEY);
    defaults.removeObjectForKey(&key);
}

fn has_saved_pinned_ids() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PINNED_IDS_PREF_KEY);
    defaults.stringForKey(&key).is_some()
}

fn partition_items<'a>(items: &'a [BarItem]) -> (Vec<&'a BarItem>, Vec<&'a BarItem>) {
    if get_top_bar_mode() == TopBarMode::AllExpanded {
        if !has_saved_pinned_ids() {
            return (items.iter().collect(), Vec::new());
        }
        let ordered_ids = load_pinned_ids();
        let mut all_ordered = Vec::with_capacity(items.len());
        let mut seen = HashSet::new();
        for id in &ordered_ids {
            if let Some(item) = items.iter().find(|entry| &entry.item.id == id) {
                all_ordered.push(item);
                seen.insert(item.item.id.as_str());
            }
        }
        for item in items {
            if !seen.contains(item.item.id.as_str()) {
                all_ordered.push(item);
            }
        }
        return (all_ordered, Vec::new());
    }

    let pinned_ids = load_pinned_ids();
    let max_pinned = effective_max_pinned();
    let mut pinned = Vec::new();
    let mut pinned_set = HashSet::new();

    for id in &pinned_ids {
        if let Some(item) = items.iter().find(|entry| &entry.item.id == id) {
            pinned.push(item);
            pinned_set.insert(item.item.id.as_str());
            if pinned.len() >= max_pinned {
                break;
            }
        }
    }

    if pinned.is_empty() {
        for item in items.iter().take(max_pinned) {
            pinned.push(item);
            pinned_set.insert(item.item.id.as_str());
        }
    }

    let menu_items = items
        .iter()
        .filter(|item| !pinned_set.contains(item.item.id.as_str()))
        .collect();

    (pinned, menu_items)
}

define_class!(
    #[unsafe(super(UIButton))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct MoreMenuButton;

    unsafe impl NSObjectProtocol for MoreMenuButton {}

    impl MoreMenuButton {
        #[unsafe(method(contextMenuInteraction:willEndForConfiguration:animator:))]
        fn will_end_menu(
            &self,
            interaction: Option<&AnyObject>,
            configuration: Option<&AnyObject>,
            animator: Option<&AnyObject>,
        ) {
            let selector = sel!(contextMenuInteraction:willEndForConfiguration:animator:);
            if UIButton::class().instance_method(selector).is_some() {
                let _: () = unsafe {
                    msg_send![
                        super(self),
                        contextMenuInteraction: interaction,
                        willEndForConfiguration: configuration,
                        animator: animator
                    ]
                };
            }
            DispatchQueue::main().exec_async(|| {
                super::ios_window_layout::flush_more_menu_if_dirty();
            });
        }
    }
);

impl MoreMenuButton {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(allocated), initWithFrame: CGRect::ZERO] }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct TopBarPressTarget;

    unsafe impl NSObjectProtocol for TopBarPressTarget {}

    impl TopBarPressTarget {
        #[unsafe(method(handleTopBarPress:))]
        fn handle_top_bar_press(&self, gesture: &UILongPressGestureRecognizer) {
            super::ios_window_layout::on_drawer_bar_press(gesture);
        }
    }
);

impl TopBarPressTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(allocated), init] }
    }
}

define_class!(
    #[unsafe(super(UIVisualEffectView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct PassThroughGlassContainer;

    unsafe impl NSObjectProtocol for PassThroughGlassContainer {}

    impl PassThroughGlassContainer {
        #[unsafe(method(pointInside:withEvent:))]
        fn point_inside(&self, point: CGPoint, event: Option<&AnyObject>) -> bool {
            let content = self.contentView();
            let subviews = content.subviews();
            let mut hit = false;
            for i in 0..subviews.count() {
                let sub = subviews.objectAtIndex(i);
                if sub.isHidden() || sub.alpha() <= 0.01 {
                    continue;
                }
                let local = sub.convertPoint_fromView(point, Some(self));
                let inside: bool =
                    unsafe { msg_send![&*sub, pointInside: local, withEvent: event] };
                if inside {
                    hit = true;
                    break;
                }
            }
            hit
        }
    }
);

impl PassThroughGlassContainer {
    fn new_with_effect(
        effect: &UIGlassContainerEffect,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(allocated), initWithEffect: effect] }
    }
}

pub(super) struct NativeDrawerBar {
    bar: SystemBar,
    host: Retained<UIView>,
    root: Retained<UIVisualEffectView>,
    root_leading_constraint: Option<Retained<NSLayoutConstraint>>,
    root_trailing_constraint: Option<Retained<NSLayoutConstraint>>,
    more_capsule: Option<Retained<UIVisualEffectView>>,
    primary_content: Option<Retained<UIView>>,
    selection_pill: Option<Retained<UIView>>,
    collapse_toggle_button: Option<Retained<UIButton>>,
    primary_less_than_more_constraint: Option<Retained<NSLayoutConstraint>>,
    primary_full_width_constraint: Option<Retained<NSLayoutConstraint>>,
    primary_all_width_constraint: Option<Retained<NSLayoutConstraint>>,
    primary_compact_width_constraint: Option<Retained<NSLayoutConstraint>>,
    stack_leading_constraint: Option<Retained<NSLayoutConstraint>>,
    stack_trailing_constraint: Option<Retained<NSLayoutConstraint>>,
    mode: TopBarMode,
    collapsible_expanded: bool,
    stack: Retained<UIStackView>,
    more_button: Option<Retained<UIButton>>,
    more_mark: Option<DrawerBarMark>,
    more_dot: Option<Retained<UIImageView>>,
    open_menu_drawer_id: Option<String>,
    more_menu_dirty: bool,
    drag_lens: Option<Retained<UIVisualEffectView>>,
    haptics: Option<Retained<UISelectionFeedbackGenerator>>,
    _press_target: Option<Retained<TopBarPressTarget>>,
    drag_active: bool,
    drag_start_index: Option<usize>,
    drag_hover_index: Option<usize>,
    drag_moved_slot: bool,
    drag_began_at: Option<Instant>,
    optimistic_open_index: Option<usize>,
    buttons: Vec<DrawerButton>,
    shown: bool,
    overlay_hidden: bool,
    window: WebviewWindow,
}

impl NativeDrawerBar {
    pub fn install(host: &UIView, bar: SystemBar, window: WebviewWindow) -> Self {
        if bar.floating {
            Self::install_floating(host, bar, window)
        } else {
            Self::install_region_bar(host, bar, window)
        }
    }

    fn install_region_bar(host: &UIView, bar: SystemBar, window: WebviewWindow) -> Self {
        let mtm = host.mtm();
        let guide = host.layoutGuideForLayoutRegion(&bar.region());
        let glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
        let capsule =
            UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm), Some(&glass));
        capsule.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        capsule.setTranslatesAutoresizingMaskIntoConstraints(false);
        let stack = UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        stack.setAxis(bar.axis());
        stack.setDistribution(UIStackViewDistribution::FillEqually);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = capsule.contentView();
        content.addSubview(&stack);
        let large_content_viewer = UILargeContentViewerInteraction::new(mtm);
        capsule.addInteraction(ProtocolObject::from_ref(&*large_content_viewer));
        host.addSubview(&capsule);
        // The region clears the corners, status bar and camera, and centers on the bar's axis.
        let placement = if bar.axis() == UILayoutConstraintAxis::Horizontal {
            [
                capsule
                    .leadingAnchor()
                    .constraintEqualToAnchor(&guide.leadingAnchor()),
                capsule
                    .centerYAnchor()
                    .constraintEqualToAnchor(&guide.centerYAnchor()),
                capsule
                    .heightAnchor()
                    .constraintEqualToAnchor(&guide.heightAnchor()),
                capsule
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor(&guide.trailingAnchor()),
            ]
        } else {
            [
                capsule
                    .topAnchor()
                    .constraintEqualToAnchor(&guide.topAnchor()),
                capsule
                    .centerXAnchor()
                    .constraintEqualToAnchor(&guide.centerXAnchor()),
                capsule
                    .widthAnchor()
                    .constraintEqualToAnchor(&guide.widthAnchor()),
                capsule
                    .bottomAnchor()
                    .constraintLessThanOrEqualToAnchor(&guide.bottomAnchor()),
            ]
        };
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&placement), mtm);
        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                stack
                    .topAnchor()
                    .constraintEqualToAnchor_constant(&content.topAnchor(), CAPSULE_PADDING),
                stack
                    .bottomAnchor()
                    .constraintEqualToAnchor_constant(&content.bottomAnchor(), -CAPSULE_PADDING),
                stack
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&content.leadingAnchor(), CAPSULE_PADDING),
                stack
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&content.trailingAnchor(), -CAPSULE_PADDING),
            ]),
            mtm,
        );
        let drawer_bar = Self {
            bar,
            host: host.retain(),
            root: capsule,
            root_leading_constraint: None,
            root_trailing_constraint: None,
            more_capsule: None,
            primary_content: None,
            selection_pill: None,
            collapse_toggle_button: None,
            primary_less_than_more_constraint: None,
            primary_full_width_constraint: None,
            primary_all_width_constraint: None,
            primary_compact_width_constraint: None,
            stack_leading_constraint: None,
            stack_trailing_constraint: None,
            mode: TopBarMode::Standard,
            collapsible_expanded: false,
            stack,
            more_button: None,
            more_mark: None,
            more_dot: None,
            open_menu_drawer_id: None,
            more_menu_dirty: false,
            drag_lens: None,
            haptics: None,
            _press_target: None,
            drag_active: false,
            drag_start_index: None,
            drag_hover_index: None,
            drag_moved_slot: false,
            drag_began_at: None,
            optimistic_open_index: None,
            buttons: Vec::new(),
            shown: true,
            overlay_hidden: false,
            window,
        };
        drawer_bar.update_visibility();
        drawer_bar
    }

    fn install_floating(host: &UIView, bar: SystemBar, window: WebviewWindow) -> Self {
        let mtm = host.mtm();
        let safe = host.safeAreaLayoutGuide();

        let container_effect = UIGlassContainerEffect::new(mtm);
        container_effect.setSpacing(ISLAND_SPACING);
        let root: Retained<UIVisualEffectView> =
            Retained::into_super(PassThroughGlassContainer::new_with_effect(
                &container_effect,
                mtm,
            ));
        root.setTranslatesAutoresizingMaskIntoConstraints(false);
        let large_content_viewer = UILargeContentViewerInteraction::new(mtm);
        root.addInteraction(ProtocolObject::from_ref(&*large_content_viewer));
        host.addSubview(&root);

        let side_margin = super::ios_input_bar::load_side_margin();
        let root_leading_constraint = root
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&safe.leadingAnchor(), side_margin);
        let root_trailing_constraint = root
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&safe.trailingAnchor(), -side_margin);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                root.topAnchor()
                    .constraintEqualToAnchor_constant(&safe.topAnchor(), FLOATING_TOP_GAP),
                root_leading_constraint.clone(),
                root_trailing_constraint.clone(),
                root.heightAnchor()
                    .constraintEqualToConstant(FLOATING_BAR_HEIGHT),
            ]),
            mtm,
        );

        let root_content = root.contentView();

        // Left primary Liquid Glass capsule (expands full width in standard/all mode, or strictly by circular slot width in collapsible mode).
        let primary_glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
        primary_glass.setInteractive(true);
        let primary_capsule = UIVisualEffectView::initWithEffect(
            UIVisualEffectView::alloc(mtm),
            Some(&primary_glass),
        );
        primary_capsule.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        primary_capsule.setTranslatesAutoresizingMaskIntoConstraints(false);

        let mode = get_top_bar_mode();
        let haptics = UISelectionFeedbackGenerator::feedbackGeneratorForView(&primary_capsule);

        let stack = UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        stack.setAxis(UILayoutConstraintAxis::Horizontal);
        stack.setDistribution(UIStackViewDistribution::FillEqually);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);

        let press_target = TopBarPressTarget::new(mtm);
        let press = UILongPressGestureRecognizer::new(mtm);
        // Only pull out the floating Liquid Glass slider on long-press; short taps fire UIAction directly.
        press.setMinimumPressDuration(0.18);
        press.setAllowableMovement(24.0);
        press.setCancelsTouchesInView(true);
        unsafe {
            press.addTarget_action(&press_target, sel!(handleTopBarPress:));
        }
        stack.addGestureRecognizer(&press);

        let collapse_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                DispatchQueue::main().exec_async(|| {
                    super::ios_window_layout::toggle_top_bar_expanded();
                });
            });
        let collapse_action =
            unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&collapse_handler), mtm) };
        let collapse_toggle_button = UIButton::buttonWithConfiguration_primaryAction(
            &UIButtonConfiguration::plainButtonConfiguration(mtm),
            Some(&collapse_action),
        );
        collapse_toggle_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        collapse_toggle_button
            .setAccessibilityLabel(Some(&NSString::from_str("展开或收起顶栏")), mtm);

        let selection_pill = UIView::new(mtm);
        selection_pill.setBackgroundColor(Some(&UIColor::labelColor().colorWithAlphaComponent(0.16)));
        selection_pill.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        selection_pill.setUserInteractionEnabled(false);
        selection_pill.setAlpha(0.0);
        selection_pill.setHidden(true);

        let primary_content = primary_capsule.contentView();
        primary_content.setClipsToBounds(true);
        primary_content.addSubview(&selection_pill);
        primary_content.addSubview(&collapse_toggle_button);
        primary_content.addSubview(&stack);

        let initial_leading = if mode == TopBarMode::Collapsible {
            CAPSULE_PADDING + COLLAPSE_BTN_WIDTH
        } else {
            CAPSULE_PADDING
        };
        let stack_leading_constraint = stack
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&primary_content.leadingAnchor(), initial_leading);
        let stack_trailing_constraint = stack
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&primary_content.trailingAnchor(), -CAPSULE_PADDING);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                collapse_toggle_button
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(
                        &primary_content.leadingAnchor(),
                        CAPSULE_PADDING,
                    ),
                collapse_toggle_button
                    .topAnchor()
                    .constraintEqualToAnchor_constant(&primary_content.topAnchor(), CAPSULE_PADDING),
                collapse_toggle_button
                    .bottomAnchor()
                    .constraintEqualToAnchor_constant(
                        &primary_content.bottomAnchor(),
                        -CAPSULE_PADDING,
                    ),
                collapse_toggle_button
                    .widthAnchor()
                    .constraintEqualToConstant(COLLAPSE_BTN_WIDTH),
                stack.topAnchor().constraintEqualToAnchor_constant(
                    &primary_content.topAnchor(),
                    CAPSULE_PADDING,
                ),
                stack.bottomAnchor().constraintEqualToAnchor_constant(
                    &primary_content.bottomAnchor(),
                    -CAPSULE_PADDING,
                ),
                stack_leading_constraint.clone(),
                stack_trailing_constraint.clone(),
            ]),
            mtm,
        );

        // Right standalone circular Liquid Glass button ("...").
        let more_glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
        more_glass.setInteractive(true);
        let more_capsule =
            UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm), Some(&more_glass));
        more_capsule.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        more_capsule.setTranslatesAutoresizingMaskIntoConstraints(false);

        let close_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                DispatchQueue::main().exec_async(|| {
                    super::ios_window_layout::close_open_more_drawer();
                });
            });
        let close_action =
            unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&close_handler), mtm) };
        let more_subclass = MoreMenuButton::new(mtm);
        more_subclass.setConfiguration(Some(&UIButtonConfiguration::plainButtonConfiguration(mtm)));
        more_subclass.addAction_forControlEvents(&close_action, UIControlEvents::PrimaryActionTriggered);
        let more_button: Retained<UIButton> = Retained::into_super(more_subclass);
        more_button.setShowsMenuAsPrimaryAction(true);
        more_button.setPreferredMenuElementOrder(UIContextMenuConfigurationElementOrder::Fixed);
        more_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        more_button.setAccessibilityLabel(Some(&NSString::from_str("更多功能与菜单")), mtm);

        let more_content = more_capsule.contentView();
        more_content.addSubview(&more_button);
        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                more_capsule
                    .widthAnchor()
                    .constraintEqualToConstant(FLOATING_BAR_HEIGHT),
                more_capsule
                    .heightAnchor()
                    .constraintEqualToConstant(FLOATING_BAR_HEIGHT),
                more_button
                    .topAnchor()
                    .constraintEqualToAnchor(&more_content.topAnchor()),
                more_button
                    .bottomAnchor()
                    .constraintEqualToAnchor(&more_content.bottomAnchor()),
                more_button
                    .leadingAnchor()
                    .constraintEqualToAnchor(&more_content.leadingAnchor()),
                more_button
                    .trailingAnchor()
                    .constraintEqualToAnchor(&more_content.trailingAnchor()),
            ]),
            mtm,
        );

        root_content.addSubview(&primary_capsule);
        root_content.addSubview(&more_capsule);

        let primary_less_than_more_constraint = primary_capsule
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(
                &more_capsule.leadingAnchor(),
                -ISLAND_SPACING,
            );
        let primary_full_width_constraint = primary_capsule
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&more_capsule.leadingAnchor(), -ISLAND_SPACING);
        let primary_all_width_constraint = primary_capsule
            .trailingAnchor()
            .constraintEqualToAnchor(&root_content.trailingAnchor());
        let primary_compact_width_constraint = primary_capsule
            .widthAnchor()
            .constraintEqualToConstant(FLOATING_BAR_HEIGHT);
        primary_compact_width_constraint.setPriority(UILayoutPriorityDefaultHigh);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                more_capsule
                    .trailingAnchor()
                    .constraintEqualToAnchor(&root_content.trailingAnchor()),
                more_capsule
                    .topAnchor()
                    .constraintEqualToAnchor(&root_content.topAnchor()),
                more_capsule
                    .bottomAnchor()
                    .constraintEqualToAnchor(&root_content.bottomAnchor()),
                primary_capsule
                    .leadingAnchor()
                    .constraintEqualToAnchor(&root_content.leadingAnchor()),
                primary_capsule
                    .topAnchor()
                    .constraintEqualToAnchor(&root_content.topAnchor()),
                primary_capsule
                    .bottomAnchor()
                    .constraintEqualToAnchor(&root_content.bottomAnchor()),
                primary_less_than_more_constraint.clone(),
            ]),
            mtm,
        );

        // Floating Clear Liquid Glass sliding lens shown while dragging across top pinned buttons.
        let lens_glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Clear, mtm);
        lens_glass.setInteractive(true);
        let drag_lens =
            UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm), Some(&lens_glass));
        drag_lens.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        drag_lens.setUserInteractionEnabled(false);
        drag_lens.setAlpha(0.0);
        drag_lens.setHidden(true);
        host.addSubview(&drag_lens);

        let drawer_bar = Self {
            bar,
            host: host.retain(),
            root,
            root_leading_constraint: Some(root_leading_constraint),
            root_trailing_constraint: Some(root_trailing_constraint),
            more_capsule: Some(more_capsule),
            primary_content: Some(primary_content),
            selection_pill: Some(selection_pill),
            collapse_toggle_button: Some(collapse_toggle_button),
            primary_less_than_more_constraint: Some(primary_less_than_more_constraint),
            primary_full_width_constraint: Some(primary_full_width_constraint),
            primary_all_width_constraint: Some(primary_all_width_constraint),
            primary_compact_width_constraint: Some(primary_compact_width_constraint),
            stack_leading_constraint: Some(stack_leading_constraint),
            stack_trailing_constraint: Some(stack_trailing_constraint),
            mode,
            collapsible_expanded: false,
            stack,
            more_button: Some(more_button),
            more_mark: None,
            more_dot: None,
            open_menu_drawer_id: None,
            more_menu_dirty: false,
            drag_lens: Some(drag_lens),
            haptics: Some(haptics),
            _press_target: Some(press_target),
            drag_active: false,
            drag_start_index: None,
            drag_hover_index: None,
            drag_moved_slot: false,
            drag_began_at: None,
            optimistic_open_index: None,
            buttons: Vec::new(),
            shown: true,
            overlay_hidden: false,
            window,
        };
        drawer_bar.apply_mode_layout(false, mtm);
        drawer_bar.update_visibility();
        drawer_bar
    }

    pub fn system_bar(&self) -> SystemBar {
        self.bar
    }

    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
        self.update_visibility();
    }

    pub fn set_overlay_hidden(&mut self, hidden: bool) {
        if self.overlay_hidden == hidden {
            return;
        }
        self.overlay_hidden = hidden;
        self.update_visibility();
    }

    pub fn set_side_margin(&self, margin: f64) {
        if !self.bar.floating {
            return;
        }
        if let Some(leading) = self.root_leading_constraint.as_ref() {
            leading.setConstant(margin);
        }
        if let Some(trailing) = self.root_trailing_constraint.as_ref() {
            trailing.setConstant(-margin);
        }
        self.root.setNeedsLayout();
        self.layout_selection_pill();
    }

    pub fn toggle_collapsible_expanded(&mut self) {
        if !self.bar.floating || self.mode != TopBarMode::Collapsible {
            return;
        }
        self.collapsible_expanded = !self.collapsible_expanded;
        if let Some(haptics) = self.haptics.as_ref() {
            haptics.selectionChanged();
        }
        let mtm = self.root.mtm();
        self.apply_mode_layout(true, mtm);
    }

    pub fn set_mode(&mut self, mode: TopBarMode, items: &[BarItem]) {
        if !self.bar.floating {
            return;
        }
        self.mode = mode;
        if mode == TopBarMode::Collapsible {
            self.collapsible_expanded = false;
        }
        self.set_items(items);
        let mtm = self.root.mtm();
        self.apply_mode_layout(true, mtm);
    }

    fn update_collapse_toggle_appearance(&self, mtm: MainThreadMarker) {
        let Some(toggle_btn) = self.collapse_toggle_button.as_ref() else {
            return;
        };
        let config = UIButtonConfiguration::plainButtonConfiguration(mtm);
        if self.collapsible_expanded {
            if let Ok(img) = system_image("chevron.left") {
                config.setImage(Some(&img));
            }
            config.setPreferredSymbolConfigurationForImage(Some(
                &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                    16.5,
                    UIImageSymbolWeight::Semibold,
                ),
            ));
            config.setBaseForegroundColor(Some(&UIColor::labelColor()));
        } else {
            let icon = render_collapse_menu_icon();
            config.setImage(Some(&icon));
            config.setPreferredSymbolConfigurationForImage(Some(
                &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                    SYMBOL_POINT_SIZE,
                    UIImageSymbolWeight::Medium,
                ),
            ));
            let any_alert = self.buttons.iter().any(|b| b.alert);
            let any_open = self.buttons.iter().any(|b| b.open);
            if any_alert {
                config.setBaseForegroundColor(Some(&UIColor::systemRedColor()));
            } else if any_open {
                config.setBaseForegroundColor(Some(&UIColor::systemBlueColor()));
            } else {
                config.setBaseForegroundColor(Some(&UIColor::labelColor()));
            }
        }
        config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
        toggle_btn.setConfiguration(Some(&config));
    }

    fn apply_mode_layout(&self, animated: bool, mtm: MainThreadMarker) {
        if !self.bar.floating {
            return;
        }
        let (
            Some(toggle_btn),
            Some(less_than_more_c),
            Some(full_c),
            Some(all_c),
            Some(compact_c),
            Some(stack_leading_c),
            Some(stack_trailing_c),
            Some(selection_pill),
        ) = (
            self.collapse_toggle_button.as_ref(),
            self.primary_less_than_more_constraint.as_ref(),
            self.primary_full_width_constraint.as_ref(),
            self.primary_all_width_constraint.as_ref(),
            self.primary_compact_width_constraint.as_ref(),
            self.stack_leading_constraint.as_ref(),
            self.stack_trailing_constraint.as_ref(),
            self.selection_pill.as_ref(),
        )
        else {
            return;
        };

        let is_collapsible = self.mode == TopBarMode::Collapsible;
        let is_all = self.mode == TopBarMode::AllExpanded;
        let show_buttons = !is_collapsible || self.collapsible_expanded;
        toggle_btn.setHidden(!is_collapsible);
        if let Some(more_capsule) = self.more_capsule.as_ref() {
            more_capsule.setHidden(is_all);
        }
        self.update_collapse_toggle_appearance(mtm);

        match self.mode {
            TopBarMode::Collapsible => {
                all_c.setActive(false);
                full_c.setActive(false);
                less_than_more_c.setActive(true);
                // Deactivate before switching priority to/from Required (1000) to avoid UIKit exception.
                compact_c.setActive(false);
                stack_leading_c.setConstant(CAPSULE_PADDING + COLLAPSE_BTN_WIDTH);
                if self.collapsible_expanded {
                    stack_trailing_c.setActive(true);
                    compact_c.setPriority(UILayoutPriorityDefaultHigh);
                    let target_w = CAPSULE_PADDING * 2.0
                        + COLLAPSE_BTN_WIDTH
                        + (self.buttons.len() as f64 * COMPACT_SLOT_WIDTH);
                    compact_c.setConstant(target_w);
                } else {
                    stack_trailing_c.setActive(false);
                    compact_c.setPriority(UILayoutPriorityRequired);
                    compact_c.setConstant(FLOATING_BAR_HEIGHT);
                }
                compact_c.setActive(true);
            }
            TopBarMode::AllExpanded => {
                compact_c.setActive(false);
                full_c.setActive(false);
                less_than_more_c.setActive(false);
                all_c.setActive(true);
                stack_leading_c.setConstant(CAPSULE_PADDING);
                stack_trailing_c.setActive(true);
            }
            TopBarMode::Standard => {
                all_c.setActive(false);
                compact_c.setActive(false);
                less_than_more_c.setActive(true);
                full_c.setActive(true);
                stack_leading_c.setConstant(CAPSULE_PADDING);
                stack_trailing_c.setActive(true);
            }
        }

        if show_buttons {
            self.stack.setHidden(false);
        } else {
            selection_pill.setAlpha(0.0);
            selection_pill.setHidden(true);
        }

        self.root.setNeedsLayout();

        let target_alpha = if show_buttons { 1.0 } else { 0.0 };
        if animated {
            let options = UIViewAnimationOptions::AllowUserInteraction
                | UIViewAnimationOptions::BeginFromCurrentState;
            let root_anim = self.root.clone();
            let stack_anim = self.stack.clone();
            let anim = RcBlock::new(move || {
                root_anim.layoutIfNeeded();
                stack_anim.setAlpha(target_alpha);
            });
            let stack_done = self.stack.clone();
            let completion = RcBlock::new(move |_finished: Bool| {
                if !show_buttons && stack_done.alpha() < 0.05 {
                    stack_done.setHidden(true);
                }
                if show_buttons {
                    DispatchQueue::main().exec_async(|| {
                        super::ios_window_layout::layout_top_bar_selection_pill();
                    });
                }
            });
            UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                0.34,
                0.0,
                0.78,
                0.0,
                options,
                &anim,
                Some(&*completion),
                mtm,
            );
        } else {
            self.stack.setAlpha(target_alpha);
            self.stack.setHidden(!show_buttons);
            if show_buttons {
                self.sync_selection_pill(false, mtm);
            }
        }
    }

    pub fn set_items(&mut self, items: &[BarItem]) {
        let mtm = self.root.mtm();
        if self.bar.floating {
            let (pinned, menu_items) = partition_items(items);
            self.sync_capsule_buttons(pinned.iter().copied(), mtm);
            self.update_more_button(items, &pinned, &menu_items, mtm, true);
            self.more_menu_dirty = false;
            self.apply_mode_layout(false, mtm);
            if !self.drag_active
                && (self.mode != TopBarMode::Collapsible || self.collapsible_expanded)
            {
                self.optimistic_open_index = None;
                self.sync_selection_pill(true, mtm);
            }
        } else {
            self.sync_capsule_buttons(items.iter(), mtm);
        }
        self.update_visibility();
    }

    /// Updates pinned buttons and updates the open customize/order submenu in-place without dismissing it.
    pub fn refresh_after_pin_change(&mut self, items: &[BarItem]) {
        if !self.bar.floating {
            self.set_items(items);
            return;
        }
        let mtm = self.root.mtm();
        let (pinned, menu_items) = partition_items(items);
        self.sync_capsule_buttons(pinned.iter().copied(), mtm);
        self.update_more_button(items, &pinned, &menu_items, mtm, false);
        self.more_menu_dirty = true;
        self.apply_mode_layout(false, mtm);
        if !self.drag_active
            && (self.mode != TopBarMode::Collapsible || self.collapsible_expanded)
        {
            self.optimistic_open_index = None;
            self.sync_selection_pill(true, mtm);
        }

        if let Some(more_button) = self.more_button.as_ref() {
            if let Some(interaction) = more_button.contextMenuInteraction() {
                let customize_children = build_customize_children(items, &pinned, mtm);
                let customize_arr = NSArray::from_retained_slice(&customize_children);
                let order_children = build_order_children(&pinned, mtm);
                let order_arr = NSArray::from_retained_slice(&order_children);
                let full_menu = build_more_menu(items, &pinned, &menu_items, &self.window, mtm);
                let customize_id = CUSTOMIZE_MENU_ID;
                let order_id = ORDER_MENU_ID;
                let order_item_prefix = ORDER_MENU_ITEM_PREFIX;
                let update_block =
                    RcBlock::new(move |visible_ptr: NonNull<UIMenu>| -> NonNull<UIMenu> {
                        let visible: &UIMenu = unsafe { visible_ptr.as_ref() };
                        let vis_id = visible.identifier().to_string();
                        let replacement = if vis_id == customize_id {
                            visible.menuByReplacingChildren(&customize_arr)
                        } else if vis_id == order_id {
                            visible.menuByReplacingChildren(&order_arr)
                        } else if vis_id.starts_with(order_item_prefix) {
                            let mut matched = None;
                            for i in 0..order_arr.count() {
                                let elem = order_arr.objectAtIndex(i);
                                if let Some(submenu) = elem.downcast_ref::<UIMenu>() {
                                    if submenu.identifier().to_string() == vis_id {
                                        matched = Some(submenu.retain());
                                        break;
                                    }
                                }
                            }
                            matched.unwrap_or_else(|| full_menu.clone())
                        } else {
                            full_menu.clone()
                        };
                        NonNull::new(Retained::autorelease_return(replacement))
                            .expect("autoreleased UIMenu is non-null")
                    });
                unsafe {
                    interaction.updateVisibleMenuWithBlock(&*update_block);
                }
            }
        }
        self.update_visibility();
    }

    pub fn flush_more_menu_if_dirty(&mut self, items: &[BarItem]) {
        if !self.more_menu_dirty {
            return;
        }
        self.more_menu_dirty = false;
        self.set_items(items);
    }

    pub fn layout_selection_pill(&self) {
        if !self.bar.floating || self.drag_active {
            return;
        }
        if self.mode == TopBarMode::Collapsible && !self.collapsible_expanded {
            if let Some(pill) = self.selection_pill.as_ref() {
                pill.setAlpha(0.0);
                pill.setHidden(true);
            }
            return;
        }
        let mtm = self.root.mtm();
        self.sync_selection_pill(false, mtm);
    }

    fn slot_rect_in_stack(&self, idx: usize) -> Option<CGRect> {
        let count = self.buttons.len();
        if count == 0 || idx >= count {
            return None;
        }
        let stack_bounds = self.stack.bounds();
        if stack_bounds.size.width <= 0.0 || stack_bounds.size.height <= 0.0 {
            return None;
        }
        let btn_frame = self.buttons[idx].button.frame();
        let (slot_x, slot_w, slot_y, slot_h) =
            if btn_frame.size.width > 0.0 && btn_frame.size.height > 0.0 {
                (
                    btn_frame.origin.x,
                    btn_frame.size.width,
                    btn_frame.origin.y,
                    btn_frame.size.height,
                )
            } else {
                let w = stack_bounds.size.width / count as f64;
                (idx as f64 * w, w, 0.0, stack_bounds.size.height)
            };
        // 5+ icons use a centered true circle; 4 or fewer keep the wider pill silhouette.
        if count >= 5 {
            let d = slot_w.min(slot_h);
            let x = slot_x + (slot_w - d) * 0.5;
            let y = slot_y + (slot_h - d) * 0.5;
            Some(CGRect::new(CGPoint::new(x, y), CGSize::new(d, d)))
        } else {
            Some(CGRect::new(
                CGPoint::new(slot_x, slot_y),
                CGSize::new(slot_w, slot_h),
            ))
        }
    }

    fn slot_rect_in_primary_content(&self, idx: usize) -> Option<CGRect> {
        let primary_content = self.primary_content.as_ref()?;
        let slot_rect = self.slot_rect_in_stack(idx)?;
        Some(primary_content.convertRect_fromView(slot_rect, Some(&self.stack)))
    }

    fn slot_rect_in_host(&self, idx: usize) -> Option<CGRect> {
        let slot_rect = self.slot_rect_in_stack(idx)?;
        Some(self.host.convertRect_fromView(slot_rect, Some(&self.stack)))
    }

    fn inflated_lens_rect_in_host(&self, center_x_in_stack: f64) -> Option<CGRect> {
        let count = self.buttons.len();
        if count == 0 {
            return None;
        }
        let stack_bounds = self.stack.bounds();
        if stack_bounds.size.width <= 0.0 {
            return None;
        }
        let slot_w = stack_bounds.size.width / count as f64;
        let lens_h = FLOATING_BAR_HEIGHT + 12.0;
        let lens_w = (slot_w * 1.24).max(lens_h);
        let min_cx = slot_w * 0.5;
        let max_cx = (stack_bounds.size.width - slot_w * 0.5).max(min_cx);
        let center_x = center_x_in_stack.clamp(min_cx, max_cx);
        let local_rect = CGRect::new(
            CGPoint::new(
                center_x - lens_w * 0.5,
                stack_bounds.size.height * 0.5 - lens_h * 0.5,
            ),
            CGSize::new(lens_w, lens_h),
        );
        Some(self.host.convertRect_fromView(local_rect, Some(&self.stack)))
    }

    fn active_pill_index(&self) -> Option<usize> {
        self.optimistic_open_index
            .filter(|&idx| idx < self.buttons.len())
            .or_else(|| self.buttons.iter().position(|b| b.open))
    }

    fn sync_selection_pill(&self, animated: bool, mtm: MainThreadMarker) {
        let Some(pill) = self.selection_pill.as_ref() else {
            return;
        };
        if self.mode == TopBarMode::Collapsible && !self.collapsible_expanded {
            pill.setAlpha(0.0);
            pill.setHidden(true);
            return;
        }
        let options = UIViewAnimationOptions::AllowUserInteraction
            | UIViewAnimationOptions::BeginFromCurrentState;
        if let Some(idx) = self.active_pill_index() {
            let Some(frame) = self.slot_rect_in_primary_content(idx) else {
                return;
            };
            let was_hidden = pill.isHidden() || pill.alpha() < 0.05;
            if was_hidden {
                pill.setFrame(frame);
                pill.setHidden(false);
            }
            if animated {
                let pill_anim = pill.clone();
                let anim = RcBlock::new(move || {
                    if !was_hidden {
                        pill_anim.setFrame(frame);
                    }
                    pill_anim.setAlpha(1.0);
                });
                UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                    0.26, 0.0, 0.82, 0.0, options, &anim, None, mtm,
                );
            } else {
                pill.setFrame(frame);
                pill.setAlpha(1.0);
            }
        } else if animated {
            let pill_anim = pill.clone();
            let anim = RcBlock::new(move || {
                pill_anim.setAlpha(0.0);
            });
            let pill_done = pill.clone();
            let completion = RcBlock::new(move |_finished: Bool| {
                if pill_done.alpha() < 0.05 {
                    pill_done.setHidden(true);
                }
            });
            UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                0.2, 0.0, 0.9, 0.0, options, &anim, Some(&*completion), mtm,
            );
        } else {
            pill.setAlpha(0.0);
            pill.setHidden(true);
        }
    }

    pub fn handle_press(&mut self, gesture: &UILongPressGestureRecognizer) {
        if !self.bar.floating
            || self.buttons.is_empty()
            || (self.mode == TopBarMode::Collapsible && !self.collapsible_expanded)
        {
            return;
        }
        let (Some(drag_lens), Some(selection_pill)) = (
            self.drag_lens.as_ref().cloned(),
            self.selection_pill.as_ref().cloned(),
        ) else {
            return;
        };
        let stack_bounds = self.stack.bounds();
        if stack_bounds.size.width <= 0.0 {
            return;
        }

        let mtm = self.root.mtm();
        let count = self.buttons.len();
        let slot_w = stack_bounds.size.width / count as f64;
        let loc = gesture.locationInView(Some(&self.stack));
        let idx = ((loc.x / slot_w).floor() as isize).clamp(0, count as isize - 1) as usize;
        let options = UIViewAnimationOptions::AllowUserInteraction
            | UIViewAnimationOptions::BeginFromCurrentState;

        match gesture.state() {
            UIGestureRecognizerState::Began => {
                self.drag_active = true;
                self.drag_start_index = Some(idx);
                self.drag_hover_index = Some(idx);
                self.drag_moved_slot = false;
                self.drag_began_at = Some(Instant::now());
                self.optimistic_open_index = None;
                if let Some(haptics) = self.haptics.as_ref() {
                    haptics.prepare();
                }
                self.apply_drag_highlights(Some(idx), mtm);
                if let (Some(start_rect), Some(inflated_rect)) = (
                    self.slot_rect_in_host(idx),
                    self.inflated_lens_rect_in_host(loc.x),
                ) {
                    drag_lens.setFrame(start_rect);
                    drag_lens.setAlpha(0.35);
                    drag_lens.setHidden(false);
                    let lens_anim = drag_lens.clone();
                    let pill_anim = selection_pill.clone();
                    let anim = RcBlock::new(move || {
                        lens_anim.setFrame(inflated_rect);
                        lens_anim.setAlpha(1.0);
                        pill_anim.setAlpha(0.0);
                    });
                    UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                        0.28, 0.0, 0.72, 0.2, options, &anim, None, mtm,
                    );
                }
            }
            UIGestureRecognizerState::Changed => {
                if self.drag_start_index != Some(idx) {
                    self.drag_moved_slot = true;
                }
                if let Some(inflated_rect) = self.inflated_lens_rect_in_host(loc.x) {
                    drag_lens.setFrame(inflated_rect);
                }
                if self.drag_hover_index != Some(idx) {
                    self.drag_hover_index = Some(idx);
                    if let Some(haptics) = self.haptics.as_ref() {
                        haptics.selectionChanged();
                    }
                    self.apply_drag_highlights(Some(idx), mtm);
                }
            }
            UIGestureRecognizerState::Ended => {
                self.drag_active = false;
                let target_open = self.buttons.get(idx).is_some_and(|b| b.open);
                let target_id = self.buttons.get(idx).map(|b| b.id.clone());
                let is_toggle_close = !self.drag_moved_slot
                    && target_open
                    && self
                        .drag_began_at
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(320));
                self.drag_hover_index = None;
                self.drag_start_index = None;
                self.drag_began_at = None;
                self.drag_moved_slot = false;

                if is_toggle_close {
                    self.optimistic_open_index = None;
                    if let Some(id) = target_id.as_deref() {
                        activate(&self.window, id);
                    }
                    if let Some(end_rect) = self.slot_rect_in_host(idx) {
                        let lens_anim = drag_lens.clone();
                        let pill_anim = selection_pill.clone();
                        let anim = RcBlock::new(move || {
                            lens_anim.setFrame(end_rect);
                            lens_anim.setAlpha(0.0);
                            pill_anim.setAlpha(0.0);
                        });
                        let lens_done = drag_lens.clone();
                        let pill_done = selection_pill.clone();
                        let completion = RcBlock::new(move |_finished: Bool| {
                            if lens_done.alpha() < 0.05 {
                                lens_done.setHidden(true);
                            }
                            if pill_done.alpha() < 0.05 {
                                pill_done.setHidden(true);
                            }
                        });
                        UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                            0.26, 0.0, 0.80, 0.0, options, &anim, Some(&*completion), mtm,
                        );
                    }
                    for drawer in self.buttons.iter() {
                        drawer.set_drag_highlight(Some(false), mtm);
                    }
                } else {
                    if !target_open {
                        if let Some(id) = target_id.as_deref() {
                            activate(&self.window, id);
                        }
                    }
                    self.optimistic_open_index = Some(idx);
                    if let Some(pill_frame) = self.slot_rect_in_primary_content(idx) {
                        selection_pill.setFrame(pill_frame);
                        selection_pill.setAlpha(0.0);
                        selection_pill.setHidden(false);
                    }
                    if let Some(end_rect) = self.slot_rect_in_host(idx) {
                        let lens_anim = drag_lens.clone();
                        let pill_anim = selection_pill.clone();
                        let anim = RcBlock::new(move || {
                            lens_anim.setFrame(end_rect);
                            lens_anim.setAlpha(0.0);
                            pill_anim.setAlpha(1.0);
                        });
                        let lens_done = drag_lens.clone();
                        let completion = RcBlock::new(move |_finished: Bool| {
                            if lens_done.alpha() < 0.05 {
                                lens_done.setHidden(true);
                            }
                        });
                        UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                            0.34, 0.0, 0.76, 0.0, options, &anim, Some(&*completion), mtm,
                        );
                    }
                    for (i, drawer) in self.buttons.iter().enumerate() {
                        drawer.set_drag_highlight(Some(i == idx), mtm);
                    }
                }
            }
            UIGestureRecognizerState::Cancelled | UIGestureRecognizerState::Failed => {
                self.drag_active = false;
                self.drag_hover_index = None;
                self.drag_start_index = None;
                self.drag_began_at = None;
                self.drag_moved_slot = false;
                let restore_idx = self.buttons.iter().position(|b| b.open);
                if let Some(r_idx) = restore_idx {
                    if let Some(pill_frame) = self.slot_rect_in_primary_content(r_idx) {
                        selection_pill.setFrame(pill_frame);
                        selection_pill.setAlpha(0.0);
                        selection_pill.setHidden(false);
                    }
                }
                let shrink_rect = restore_idx
                    .and_then(|r| self.slot_rect_in_host(r))
                    .or_else(|| self.slot_rect_in_host(idx));
                let target_pill_alpha = if restore_idx.is_some() { 1.0 } else { 0.0 };
                let lens_anim = drag_lens.clone();
                let pill_anim = selection_pill.clone();
                let anim = RcBlock::new(move || {
                    if let Some(rect) = shrink_rect {
                        lens_anim.setFrame(rect);
                    }
                    lens_anim.setAlpha(0.0);
                    pill_anim.setAlpha(target_pill_alpha);
                });
                let lens_done = drag_lens.clone();
                let pill_done = selection_pill.clone();
                let completion = RcBlock::new(move |_finished: Bool| {
                    if lens_done.alpha() < 0.05 {
                        lens_done.setHidden(true);
                    }
                    if pill_done.alpha() < 0.05 {
                        pill_done.setHidden(true);
                    }
                });
                UIView::animateWithDuration_delay_usingSpringWithDamping_initialSpringVelocity_options_animations_completion(
                    0.26, 0.0, 0.80, 0.0, options, &anim, Some(&*completion), mtm,
                );
                self.apply_drag_highlights(None, mtm);
            }
            _ => {}
        }
    }

    fn apply_drag_highlights(&self, hover_idx: Option<usize>, mtm: MainThreadMarker) {
        for (i, drawer) in self.buttons.iter().enumerate() {
            drawer.set_drag_highlight(hover_idx.map(|h| h == i), mtm);
        }
    }

    fn sync_capsule_buttons<'a>(
        &mut self,
        items: impl Iterator<Item = &'a BarItem> + Clone,
        mtm: MainThreadMarker,
    ) {
        let same_drawers = self
            .buttons
            .iter()
            .map(|drawer| drawer.id.as_str())
            .eq(items.clone().map(|bar_item| bar_item.item.id.as_str()));
        if !same_drawers {
            for drawer in self.buttons.drain(..) {
                drawer.button.removeFromSuperview();
            }
            for bar_item in items.clone() {
                let drawer =
                    DrawerButton::new(&bar_item.item.id, &self.window, self.bar.axis(), mtm);
                self.stack.addArrangedSubview(&drawer.button);
                self.buttons.push(drawer);
            }
        }
        for (drawer, bar_item) in self.buttons.iter_mut().zip(items) {
            drawer.present(bar_item, self.bar.floating, mtm);
        }
    }

    fn update_more_button(
        &mut self,
        all_items: &[BarItem],
        pinned_items: &[&BarItem],
        menu_items: &[&BarItem],
        mtm: MainThreadMarker,
        replace_menu: bool,
    ) {
        if self.more_button.is_none() {
            return;
        }

        let open_menu_id = menu_items
            .iter()
            .find(|item| item.item.open)
            .map(|item| item.item.id.clone());
        let any_open = open_menu_id.is_some();
        self.open_menu_drawer_id = open_menu_id;
        let more_button = self.more_button.as_ref().expect("checked more_button");
        let has_alert = menu_items
            .iter()
            .any(|item| item.item.mark == Some(DrawerBarMark::Alert));
        let has_working = menu_items
            .iter()
            .any(|item| item.item.mark == Some(DrawerBarMark::Working));
        let has_unread = menu_items
            .iter()
            .any(|item| item.item.mark == Some(DrawerBarMark::Unread));

        let next_mark = if has_alert {
            Some(DrawerBarMark::Alert)
        } else if has_working {
            Some(DrawerBarMark::Working)
        } else if has_unread {
            Some(DrawerBarMark::Unread)
        } else {
            None
        };

        let config = UIButtonConfiguration::plainButtonConfiguration(mtm);
        if any_open {
            apply_selected_glass_pill(&config, mtm);
        }
        if let Ok(ellipsis) = system_image("ellipsis") {
            config.setImage(Some(&ellipsis));
        }
        config.setPreferredSymbolConfigurationForImage(Some(
            &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                SYMBOL_POINT_SIZE,
                UIImageSymbolWeight::Medium,
            ),
        ));
        config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
        if has_alert {
            config.setBaseForegroundColor(Some(&UIColor::systemRedColor()));
        } else if any_open {
            config.setBaseForegroundColor(Some(&UIColor::systemBlueColor()));
        } else {
            config.setBaseForegroundColor(Some(&UIColor::labelColor()));
        }
        more_button.setConfiguration(Some(&config));
        more_button.setSelected(false);

        if self.more_mark != next_mark {
            self.more_mark = next_mark;
            if let Some(dot) = self.more_dot.take() {
                dot.removeFromSuperview();
            }
            if let Some(mark) = next_mark {
                if let Ok(circle) = system_image("circle.fill") {
                    let dot = add_dot(more_button, &circle, mtm);
                    if mark == DrawerBarMark::Alert {
                        unsafe {
                            dot.setTintColor(Some(&UIColor::systemRedColor()));
                        }
                    } else if mark == DrawerBarMark::Working {
                        let effect: Retained<AnyObject> =
                            unsafe { msg_send![class!(NSSymbolBreatheEffect), effect] };
                        let _: () = unsafe { msg_send![&*dot, addSymbolEffect: &*effect] };
                    }
                    self.more_dot = Some(dot);
                }
            }
        }

        more_button.setShowsMenuAsPrimaryAction(!any_open);
        if replace_menu {
            let menu = build_more_menu(all_items, pinned_items, menu_items, &self.window, mtm);
            more_button.setMenu(Some(&menu));
        }
    }

    pub fn close_open_more_drawer(&self) {
        if let Some(id) = self.open_menu_drawer_id.as_deref() {
            activate(&self.window, id);
        }
    }

    /// Follows the status bar so the glyphs stay legible over the same backdrop.
    pub fn set_status_bar_style(&self, style: UIStatusBarStyle) {
        let interface_style = match style {
            UIStatusBarStyle::DarkContent => UIUserInterfaceStyle::Light,
            UIStatusBarStyle::LightContent => UIUserInterfaceStyle::Dark,
            _ => UIUserInterfaceStyle::Unspecified,
        };
        self.root.setOverrideUserInterfaceStyle(interface_style);
        if let Some(drag_lens) = self.drag_lens.as_ref() {
            drag_lens.setOverrideUserInterfaceStyle(interface_style);
        }
    }

    pub fn remove(self) {
        self.root.removeFromSuperview();
        if let Some(drag_lens) = self.drag_lens {
            drag_lens.removeFromSuperview();
        }
    }

    fn update_visibility(&self) {
        let empty = self.buttons.is_empty() && self.more_button.is_none();
        let hidden = !self.shown || self.overlay_hidden || empty;
        self.root.setHidden(hidden);
        if hidden {
            if let Some(drag_lens) = self.drag_lens.as_ref() {
                drag_lens.setHidden(true);
                drag_lens.setAlpha(0.0);
            }
            if let Some(selection_pill) = self.selection_pill.as_ref() {
                selection_pill.setHidden(true);
                selection_pill.setAlpha(0.0);
            }
        }
    }
}

fn build_customize_children(
    all_items: &[BarItem],
    pinned_items: &[&BarItem],
    mtm: MainThreadMarker,
) -> Vec<Retained<UIMenuElement>> {
    let pinned_set: HashSet<&str> = pinned_items
        .iter()
        .map(|entry| entry.item.id.as_str())
        .collect();
    let pinned_count = pinned_set.len();

    let mut toggle_actions: Vec<Retained<UIMenuElement>> = Vec::with_capacity(all_items.len());
    for bar_item in all_items {
        let is_pinned = pinned_set.contains(bar_item.item.id.as_str());
        let id = bar_item.item.id.clone();
        let handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                let id = id.clone();
                DispatchQueue::main().exec_async(move || {
                    super::ios_window_layout::toggle_pinned_drawer_id(id);
                });
            });
        let title = NSString::from_str(display_title(&bar_item.item));
        let action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &title,
                Some(&bar_item.image),
                None,
                RcBlock::as_ptr(&handler),
                mtm,
            )
        };
        if is_pinned {
            action.setState(UIMenuElementState::On);
            if pinned_count <= 1 {
                action.setAttributes(UIMenuElementAttributes::Disabled);
            } else {
                action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
            }
        } else if pinned_count >= effective_max_pinned() {
            action.setAttributes(UIMenuElementAttributes::Disabled);
        } else {
            action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
        }
        toggle_actions.push(Retained::into_super(action));
    }

    let reset_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
        RcBlock::new(move |_action: NonNull<UIAction>| {
            DispatchQueue::main().exec_async(|| {
                super::ios_window_layout::reset_pinned_drawer_ids();
            });
        });
    let reset_icon = system_image("arrow.counterclockwise").ok();
    let reset_action = unsafe {
        UIAction::actionWithTitle_image_identifier_handler(
            &NSString::from_str("恢复默认顶栏"),
            reset_icon.as_deref(),
            None,
            RcBlock::as_ptr(&reset_handler),
            mtm,
        )
    };
    reset_action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
    let reset_inline = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(reset_action)]),
        mtm,
    );

    toggle_actions.push(Retained::into_super(reset_inline));
    toggle_actions
}

fn build_order_children(
    pinned_items: &[&BarItem],
    mtm: MainThreadMarker,
) -> Vec<Retained<UIMenuElement>> {
    let total = pinned_items.len();
    let mut entries: Vec<Retained<UIMenuElement>> = Vec::with_capacity(total + 1);

    for (pos, bar_item) in pinned_items.iter().enumerate() {
        let id_left = bar_item.item.id.clone();
        let left_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                let id = id_left.clone();
                DispatchQueue::main().exec_async(move || {
                    super::ios_window_layout::move_pinned_drawer_id(id, -1);
                });
            });
        let left_icon = system_image("arrow.left").ok();
        let left_action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &NSString::from_str("向左移"),
                left_icon.as_deref(),
                None,
                RcBlock::as_ptr(&left_handler),
                mtm,
            )
        };
        if pos == 0 {
            left_action.setAttributes(UIMenuElementAttributes::Disabled);
        } else {
            left_action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
        }

        let id_right = bar_item.item.id.clone();
        let right_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                let id = id_right.clone();
                DispatchQueue::main().exec_async(move || {
                    super::ios_window_layout::move_pinned_drawer_id(id, 1);
                });
            });
        let right_icon = system_image("arrow.right").ok();
        let right_action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &NSString::from_str("向右移"),
                right_icon.as_deref(),
                None,
                RcBlock::as_ptr(&right_handler),
                mtm,
            )
        };
        if pos + 1 >= total {
            right_action.setAttributes(UIMenuElementAttributes::Disabled);
        } else {
            right_action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
        }

        let id_first = bar_item.item.id.clone();
        let first_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                let id = id_first.clone();
                DispatchQueue::main().exec_async(move || {
                    super::ios_window_layout::move_pinned_drawer_id(id, -999);
                });
            });
        let first_icon = system_image("arrow.left.to.line").ok();
        let first_action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &NSString::from_str("移到最左"),
                first_icon.as_deref(),
                None,
                RcBlock::as_ptr(&first_handler),
                mtm,
            )
        };
        if pos == 0 {
            first_action.setAttributes(UIMenuElementAttributes::Disabled);
        } else {
            first_action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
        }

        let title = format!("{}. {}", pos + 1, display_title(&bar_item.item));
        let item_menu_id = NSString::from_str(&format!("{ORDER_MENU_ITEM_PREFIX}{}", bar_item.item.id));
        let item_menu = UIMenu::menuWithTitle_image_identifier_options_children(
            &NSString::from_str(&title),
            Some(&bar_item.image),
            Some(&item_menu_id),
            UIMenuOptions::empty(),
            &NSArray::from_retained_slice(&[
                Retained::into_super(left_action),
                Retained::into_super(right_action),
                Retained::into_super(first_action),
            ]),
            mtm,
        );
        entries.push(Retained::into_super(item_menu));
    }

    let reset_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
        RcBlock::new(move |_action: NonNull<UIAction>| {
            DispatchQueue::main().exec_async(|| {
                super::ios_window_layout::reset_pinned_drawer_ids();
            });
        });
    let reset_icon = system_image("arrow.counterclockwise").ok();
    let reset_action = unsafe {
        UIAction::actionWithTitle_image_identifier_handler(
            &NSString::from_str("恢复原版顶栏顺序"),
            reset_icon.as_deref(),
            None,
            RcBlock::as_ptr(&reset_handler),
            mtm,
        )
    };
    reset_action.setAttributes(UIMenuElementAttributes::KeepsMenuPresented);
    let reset_inline = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(reset_action)]),
        mtm,
    );
    entries.push(Retained::into_super(reset_inline));
    entries
}

fn build_mode_submenu(mtm: MainThreadMarker) -> Retained<UIMenu> {
    let current = get_top_bar_mode();
    let specs = [
        (TopBarMode::Standard, "标准模式（精简 + 三点）", "rectangle.split.2x1"),
        (TopBarMode::Collapsible, "左上角收起模式", "sidebar.left"),
        (TopBarMode::AllExpanded, "原版全展开模式", "square.grid.3x1.below.line.grid.1x2"),
    ];
    let mut actions: Vec<Retained<UIMenuElement>> = Vec::with_capacity(specs.len());
    for (mode, label, icon_name) in specs {
        let handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                DispatchQueue::main().exec_async(move || {
                    super::ios_window_layout::set_top_bar_mode(mode);
                });
            });
        let icon = system_image(icon_name).ok();
        let action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &NSString::from_str(label),
                icon.as_deref(),
                None,
                RcBlock::as_ptr(&handler),
                mtm,
            )
        };
        if current == mode {
            action.setState(UIMenuElementState::On);
        }
        actions.push(Retained::into_super(action));
    }
    let mode_icon = system_image("menubar.rectangle").ok();
    UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str("顶栏模式"),
        mode_icon.as_deref(),
        None,
        UIMenuOptions::empty(),
        &NSArray::from_retained_slice(&actions),
        mtm,
    )
}

fn build_more_menu(
    all_items: &[BarItem],
    pinned_items: &[&BarItem],
    menu_items: &[&BarItem],
    window: &WebviewWindow,
    mtm: MainThreadMarker,
) -> Retained<UIMenu> {
    let mut top_sections: Vec<Retained<UIMenuElement>> = Vec::new();
    let groups_order = ["外观与人设", "连接与系统", "核心创作", "扩展动态项"];

    for group_title in groups_order {
        let group_entries: Vec<&&BarItem> = menu_items
            .iter()
            .filter(|item| drawer_group(&item.item.id) == group_title)
            .collect();
        if group_entries.is_empty() {
            continue;
        }
        let mut actions: Vec<Retained<UIMenuElement>> = Vec::with_capacity(group_entries.len());
        for bar_item in group_entries {
            let id = bar_item.item.id.clone();
            let win = window.clone();
            let handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
                RcBlock::new(move |_action: NonNull<UIAction>| activate(&win, &id));
            let title = NSString::from_str(display_title(&bar_item.item));
            let action = unsafe {
                UIAction::actionWithTitle_image_identifier_handler(
                    &title,
                    Some(&bar_item.image),
                    None,
                    RcBlock::as_ptr(&handler),
                    mtm,
                )
            };
            if bar_item.item.open {
                action.setState(UIMenuElementState::On);
            }
            if bar_item.item.mark == Some(DrawerBarMark::Alert) {
                action.setAttributes(UIMenuElementAttributes::Destructive);
            }
            actions.push(Retained::into_super(action));
        }

        let section = UIMenu::menuWithTitle_image_identifier_options_children(
            &NSString::from_str(group_title),
            None,
            None,
            UIMenuOptions::DisplayInline,
            &NSArray::from_retained_slice(&actions),
            mtm,
        );
        top_sections.push(Retained::into_super(section));
    }

    let mode_submenu = build_mode_submenu(mtm);

    let customize_children = build_customize_children(all_items, pinned_items, mtm);
    let customize_icon = system_image("slider.horizontal.2.square.on.square").ok();
    let customize_id = NSString::from_str(CUSTOMIZE_MENU_ID);
    let customize_submenu = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str("自定义顶栏按钮"),
        customize_icon.as_deref(),
        Some(&customize_id),
        UIMenuOptions::empty(),
        &NSArray::from_retained_slice(&customize_children),
        mtm,
    );

    let order_children = build_order_children(pinned_items, mtm);
    let order_icon = system_image("arrow.left.arrow.right").ok();
    let order_id = NSString::from_str(ORDER_MENU_ID);
    let order_submenu = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str("调整顶栏顺序"),
        order_icon.as_deref(),
        Some(&order_id),
        UIMenuOptions::empty(),
        &NSArray::from_retained_slice(&order_children),
        mtm,
    );

    let customize_section = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[
            Retained::into_super(mode_submenu),
            Retained::into_super(customize_submenu),
            Retained::into_super(order_submenu),
        ]),
        mtm,
    );
    top_sections.push(Retained::into_super(customize_section));

    let disable_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
        RcBlock::new(move |_action: NonNull<UIAction>| {
            DispatchQueue::main().exec_async(|| {
                super::ios_window_layout::set_liquid_glass_enabled_sync(false);
            });
        });
    let disable_icon = system_image("arrow.uturn.backward.circle").ok();
    let disable_action = unsafe {
        UIAction::actionWithTitle_image_identifier_handler(
            &NSString::from_str("关闭液态玻璃（切回原版）"),
            disable_icon.as_deref(),
            None,
            RcBlock::as_ptr(&disable_handler),
            mtm,
        )
    };
    let disable_inline = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(disable_action)]),
        mtm,
    );
    top_sections.push(Retained::into_super(disable_inline));

    UIMenu::menuWithChildren(&NSArray::from_retained_slice(&top_sections), mtm)
}

struct DrawerButton {
    id: String,
    button: Retained<UIButton>,
    image: Option<Retained<UIImage>>,
    floating: bool,
    open: bool,
    alert: bool,
    mark: Option<DrawerBarMark>,
    dot: Option<Retained<UIImageView>>,
}

impl DrawerButton {
    fn new(
        id: &str,
        window: &WebviewWindow,
        axis: UILayoutConstraintAxis,
        mtm: MainThreadMarker,
    ) -> Self {
        let handler: RcBlock<dyn Fn(NonNull<UIAction>)> = {
            let window = window.clone();
            let id = id.to_owned();
            RcBlock::new(move |_action: NonNull<UIAction>| activate(&window, &id))
        };
        let action = unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&handler), mtm) };
        let button = UIButton::buttonWithConfiguration_primaryAction(
            &UIButtonConfiguration::plainButtonConfiguration(mtm),
            Some(&action),
        );
        button.setShowsLargeContentViewer(true);
        // Equal buttons shrink together when the region is shorter than the drawers need.
        let length = if axis == UILayoutConstraintAxis::Horizontal {
            button.widthAnchor()
        } else {
            button.heightAnchor()
        }
        .constraintEqualToConstant(BUTTON_LENGTH);
        length.setPriority(UILayoutPriorityDefaultHigh);
        length.setActive(true);
        Self {
            id: id.to_owned(),
            button,
            image: None,
            floating: false,
            open: false,
            alert: false,
            mark: None,
            dot: None,
        }
    }

    fn present(&mut self, bar_item: &BarItem, floating: bool, mtm: MainThreadMarker) {
        let title = NSString::from_str(display_title(&bar_item.item));
        self.image = Some(bar_item.image.clone());
        self.floating = floating;
        self.open = bar_item.item.open;
        self.alert = bar_item.item.mark == Some(DrawerBarMark::Alert);
        self.button.setConfiguration(Some(&configuration_for_state(
            &bar_item.image,
            self.floating,
            self.open,
            self.alert,
            None,
            mtm,
        )));
        self.button.setSelected(!self.floating && bar_item.item.open);
        self.button.setAccessibilityLabel(Some(&title), mtm);
        self.button.setLargeContentTitle(Some(&title));
        self.button.setLargeContentImage(Some(&bar_item.image));
        if self.mark == bar_item.item.mark {
            return;
        }
        self.mark = bar_item.item.mark;
        if let Some(dot) = self.dot.take() {
            dot.removeFromSuperview();
        }
        if matches!(
            self.mark,
            Some(DrawerBarMark::Working | DrawerBarMark::Unread)
        ) {
            self.dot = bar_item.dot.as_ref().map(|image| {
                let dot = add_dot(&self.button, image, mtm);
                if self.mark == Some(DrawerBarMark::Working) {
                    // The page's badge breathes while work runs.
                    let effect: Retained<AnyObject> =
                        unsafe { msg_send![class!(NSSymbolBreatheEffect), effect] };
                    let _: () = unsafe { msg_send![&*dot, addSymbolEffect: &*effect] };
                }
                dot
            });
        }
    }

    fn set_drag_highlight(&self, active_override: Option<bool>, mtm: MainThreadMarker) {
        let Some(image) = self.image.as_ref() else {
            return;
        };
        self.button.setConfiguration(Some(&configuration_for_state(
            image,
            self.floating,
            self.open,
            self.alert,
            active_override,
            mtm,
        )));
    }
}

fn add_dot(button: &UIButton, image: &UIImage, mtm: MainThreadMarker) -> Retained<UIImageView> {
    let dot = UIImageView::initWithImage(UIImageView::alloc(mtm), Some(image));
    dot.setPreferredSymbolConfiguration(Some(
        &UIImageSymbolConfiguration::configurationWithPointSize(DOT_POINT_SIZE),
    ));
    dot.setUserInteractionEnabled(false);
    dot.setTranslatesAutoresizingMaskIntoConstraints(false);
    button.addSubview(&dot);
    NSLayoutConstraint::activateConstraints(
        &NSArray::from_retained_slice(&[
            dot.centerXAnchor()
                .constraintEqualToAnchor_constant(&button.centerXAnchor(), DOT_OFFSET),
            dot.centerYAnchor()
                .constraintEqualToAnchor_constant(&button.centerYAnchor(), -DOT_OFFSET),
        ]),
        mtm,
    );
    dot
}

fn apply_selected_glass_pill(configuration: &UIButtonConfiguration, mtm: MainThreadMarker) {
    let bg = UIBackgroundConfiguration::clearConfiguration(mtm);
    bg.setBackgroundColor(Some(&UIColor::labelColor().colorWithAlphaComponent(0.16)));
    bg.setCornerRadius(20.0);
    configuration.setBackground(&bg);
}

fn configuration_for_state(
    image: &UIImage,
    floating: bool,
    open: bool,
    alert: bool,
    active_override: Option<bool>,
    mtm: MainThreadMarker,
) -> Retained<UIButtonConfiguration> {
    let configuration = UIButtonConfiguration::plainButtonConfiguration(mtm);
    let is_active = active_override.unwrap_or(open);
    if floating {
        configuration.setBackground(&UIBackgroundConfiguration::clearConfiguration(mtm));
    } else if open && active_override.is_none() {
        apply_selected_glass_pill(&configuration, mtm);
    }
    configuration.setImage(Some(image));
    configuration.setPreferredSymbolConfigurationForImage(Some(
        &UIImageSymbolConfiguration::configurationWithPointSize_weight(
            SYMBOL_POINT_SIZE,
            UIImageSymbolWeight::Medium,
        ),
    ));
    configuration.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
    if alert {
        configuration.setBaseForegroundColor(Some(&UIColor::systemRedColor()));
    } else if is_active {
        configuration.setBaseForegroundColor(Some(&UIColor::systemBlueColor()));
    } else {
        configuration.setBaseForegroundColor(Some(&UIColor::labelColor()));
    }
    configuration
}

fn activate(window: &WebviewWindow, id: &str) {
    let detail = serde_json::json!({ "id": id });
    if let Err(error) = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('tt-drawer-bar-activate',{{detail:{detail}}}));"
    )) {
        tracing::warn!("Activate drawer bar button {id}: {error}");
    }
}
