//! The page's top-level drawers as native Liquid Glass buttons (iOS 26.0+) and system bar regions (iOS 27.1+).
use std::collections::HashSet;
use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, available, class, msg_send};
use objc2_foundation::{NSArray, NSInteger, NSString, NSUserDefaults};
use objc2_ui_kit::{
    NSLayoutConstraint, NSObjectUIAccessibility, UIAction, UIButton, UIButtonConfiguration,
    UIButtonConfigurationCornerStyle, UIColor, UICornerConfiguration, UIGlassContainerEffect,
    UIGlassEffect, UIGlassEffectStyle, UIImage, UIImageSymbolConfiguration, UIImageSymbolWeight,
    UIImageView, UILargeContentViewerInteraction, UILayoutConstraintAxis,
    UILayoutPriorityDefaultHigh, UIMenu, UIMenuElement, UIMenuElementAttributes, UIMenuElementState,
    UIMenuOptions, UIRectEdge, UIStackView, UIStackViewAlignment, UIStackViewDistribution,
    UIStatusBarStyle, UITraitEnvironment, UIUserInterfaceStyle, UIView, UIViewLayoutRegion,
    UIVisualEffectView,
};
use tauri::WebviewWindow;
use tt_contracts::window_layout::{DrawerBarEdge, DrawerBarItem, DrawerBarMark};
use tt_domain::errors::DomainError;

const BAR_EXTENT: f64 = 56.0;
const BUTTON_LENGTH: f64 = 44.0;
const CAPSULE_PADDING: f64 = 6.0;
const FLOATING_BAR_HEIGHT: f64 = 52.0;
const FLOATING_TOP_GAP: f64 = 6.0;
const FLOATING_SIDE_MARGIN: f64 = 16.0;
const ISLAND_SPACING: f64 = 10.0;
const SYMBOL_POINT_SIZE: f64 = 20.0;
const DOT_POINT_SIZE: f64 = 7.0;
/// Puts the dot on the glyph's top trailing corner, where the page draws its badge.
const DOT_OFFSET: f64 = 11.0;
const VERTICAL_BAR_EDGE_UNSPECIFIED: NSInteger = 0;

const MAX_PINNED_BUTTONS: usize = 4;
const PINNED_IDS_PREF_KEY: &str = "tt.ios.drawer_bar.pinned_ids";
const DEFAULT_PINNED_IDS: [&str; 4] = [
    "ai-config-button",
    "sys-settings-button",
    "WI-SP-button",
    "rightNavHolder",
];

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
            let image = system_image(symbol_name(&item.id))?;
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
        "sys-settings-button" => "powerplug",
        "advanced-formatting-button" => "textformat",
        "WI-SP-button" => "book.closed",
        "user-settings-button" => "person.badge.gearshape",
        "backgrounds-button" => "photo",
        "extensions-settings-button" => "puzzlepiece.extension",
        "persona-management-button" => "face.smiling",
        "rightNavHolder" => "person.text.rectangle",
        // Drawers added by extensions have no native symbol.
        _ => "square.grid.2x2",
    }
}

fn display_title(item: &DrawerBarItem) -> &str {
    let trimmed = item.title.trim();
    if !trimmed.is_empty() {
        return trimmed;
    }
    match item.id.as_str() {
        "ai-config-button" => "AI 预设",
        "sys-settings-button" => "API 连接",
        "advanced-formatting-button" => "高级格式化",
        "WI-SP-button" => "世界书",
        "user-settings-button" => "用户设置",
        "backgrounds-button" => "背景壁纸",
        "extensions-settings-button" => "扩展插件",
        "persona-management-button" => "角色人设",
        "rightNavHolder" => "角色管理",
        _ => "扩展功能",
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
    if let Some(pos) = ids.iter().position(|existing| existing == id) {
        if ids.len() > 1 {
            ids.remove(pos);
            save_pinned_ids(&ids);
        }
    } else if ids.len() < MAX_PINNED_BUTTONS {
        ids.push(id.to_owned());
        save_pinned_ids(&ids);
    }
}

pub(super) fn reset_pinned_ids() {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(PINNED_IDS_PREF_KEY);
    defaults.removeObjectForKey(&key);
}

fn partition_items<'a>(items: &'a [BarItem]) -> (Vec<&'a BarItem>, Vec<&'a BarItem>) {
    let pinned_ids = load_pinned_ids();
    let mut pinned = Vec::new();
    let mut pinned_set = HashSet::new();

    for id in &pinned_ids {
        if let Some(item) = items.iter().find(|entry| &entry.item.id == id) {
            pinned.push(item);
            pinned_set.insert(item.item.id.as_str());
            if pinned.len() >= MAX_PINNED_BUTTONS {
                break;
            }
        }
    }

    if pinned.is_empty() {
        for item in items.iter().take(MAX_PINNED_BUTTONS) {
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

pub(super) struct NativeDrawerBar {
    bar: SystemBar,
    root: Retained<UIVisualEffectView>,
    stack: Retained<UIStackView>,
    more_button: Option<Retained<UIButton>>,
    more_mark: Option<DrawerBarMark>,
    more_dot: Option<Retained<UIImageView>>,
    buttons: Vec<DrawerButton>,
    shown: bool,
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
            root: capsule,
            stack,
            more_button: None,
            more_mark: None,
            more_dot: None,
            buttons: Vec::new(),
            shown: true,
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
        let root = UIVisualEffectView::initWithEffect(
            UIVisualEffectView::alloc(mtm),
            Some(&container_effect),
        );
        root.setTranslatesAutoresizingMaskIntoConstraints(false);
        let large_content_viewer = UILargeContentViewerInteraction::new(mtm);
        root.addInteraction(ProtocolObject::from_ref(&*large_content_viewer));
        host.addSubview(&root);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                root.topAnchor()
                    .constraintEqualToAnchor_constant(&safe.topAnchor(), FLOATING_TOP_GAP),
                root.leadingAnchor()
                    .constraintEqualToAnchor_constant(&safe.leadingAnchor(), FLOATING_SIDE_MARGIN),
                root.trailingAnchor()
                    .constraintEqualToAnchor_constant(&safe.trailingAnchor(), -FLOATING_SIDE_MARGIN),
                root.heightAnchor()
                    .constraintEqualToConstant(FLOATING_BAR_HEIGHT),
            ]),
            mtm,
        );

        let outer_stack =
            UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        outer_stack.setAxis(UILayoutConstraintAxis::Horizontal);
        outer_stack.setAlignment(UIStackViewAlignment::Fill);
        outer_stack.setDistribution(UIStackViewDistribution::Fill);
        outer_stack.setSpacing(ISLAND_SPACING);
        outer_stack.setTranslatesAutoresizingMaskIntoConstraints(false);

        let root_content = root.contentView();
        root_content.addSubview(&outer_stack);
        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                outer_stack
                    .topAnchor()
                    .constraintEqualToAnchor(&root_content.topAnchor()),
                outer_stack
                    .bottomAnchor()
                    .constraintEqualToAnchor(&root_content.bottomAnchor()),
                outer_stack
                    .leadingAnchor()
                    .constraintEqualToAnchor(&root_content.leadingAnchor()),
                outer_stack
                    .trailingAnchor()
                    .constraintEqualToAnchor(&root_content.trailingAnchor()),
            ]),
            mtm,
        );

        // Left primary Liquid Glass capsule (4 pinned buttons).
        let primary_glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
        primary_glass.setInteractive(true);
        let primary_capsule = UIVisualEffectView::initWithEffect(
            UIVisualEffectView::alloc(mtm),
            Some(&primary_glass),
        );
        primary_capsule.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
        primary_capsule.setTranslatesAutoresizingMaskIntoConstraints(false);

        let stack = UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        stack.setAxis(UILayoutConstraintAxis::Horizontal);
        stack.setDistribution(UIStackViewDistribution::FillEqually);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);

        let primary_content = primary_capsule.contentView();
        primary_content.addSubview(&stack);
        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                stack.topAnchor().constraintEqualToAnchor_constant(
                    &primary_content.topAnchor(),
                    CAPSULE_PADDING,
                ),
                stack.bottomAnchor().constraintEqualToAnchor_constant(
                    &primary_content.bottomAnchor(),
                    -CAPSULE_PADDING,
                ),
                stack.leadingAnchor().constraintEqualToAnchor_constant(
                    &primary_content.leadingAnchor(),
                    CAPSULE_PADDING,
                ),
                stack.trailingAnchor().constraintEqualToAnchor_constant(
                    &primary_content.trailingAnchor(),
                    -CAPSULE_PADDING,
                ),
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

        let more_button = UIButton::buttonWithConfiguration_primaryAction(
            &UIButtonConfiguration::plainButtonConfiguration(mtm),
            None,
        );
        more_button.setShowsMenuAsPrimaryAction(true);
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

        outer_stack.addArrangedSubview(&primary_capsule);
        outer_stack.addArrangedSubview(&more_capsule);

        let drawer_bar = Self {
            bar,
            root,
            stack,
            more_button: Some(more_button),
            more_mark: None,
            more_dot: None,
            buttons: Vec::new(),
            shown: true,
            window,
        };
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

    pub fn set_items(&mut self, items: &[BarItem]) {
        let mtm = self.root.mtm();
        if self.bar.floating {
            let (pinned, menu_items) = partition_items(items);
            self.sync_capsule_buttons(pinned.iter().copied(), mtm);
            self.update_more_button(items, &pinned, &menu_items, mtm);
        } else {
            self.sync_capsule_buttons(items.iter(), mtm);
        }
        self.update_visibility();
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
            drawer.present(bar_item, mtm);
        }
    }

    fn update_more_button(
        &mut self,
        all_items: &[BarItem],
        pinned_items: &[&BarItem],
        menu_items: &[&BarItem],
        mtm: MainThreadMarker,
    ) {
        let Some(more_button) = self.more_button.as_ref() else {
            return;
        };

        let any_open = menu_items.iter().any(|item| item.item.open);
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

        let config = if any_open {
            UIButtonConfiguration::tintedButtonConfiguration(mtm)
        } else {
            UIButtonConfiguration::plainButtonConfiguration(mtm)
        };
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
        } else if !any_open {
            config.setBaseForegroundColor(Some(&UIColor::labelColor()));
        }
        more_button.setConfiguration(Some(&config));
        more_button.setSelected(any_open);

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

        let menu = build_more_menu(all_items, pinned_items, menu_items, &self.window, mtm);
        more_button.setMenu(Some(&menu));
    }

    /// Follows the status bar so the glyphs stay legible over the same backdrop.
    pub fn set_status_bar_style(&self, style: UIStatusBarStyle) {
        let interface_style = match style {
            UIStatusBarStyle::DarkContent => UIUserInterfaceStyle::Light,
            UIStatusBarStyle::LightContent => UIUserInterfaceStyle::Dark,
            _ => UIUserInterfaceStyle::Unspecified,
        };
        self.root.setOverrideUserInterfaceStyle(interface_style);
    }

    pub fn remove(self) {
        self.root.removeFromSuperview();
    }

    fn update_visibility(&self) {
        let empty = self.buttons.is_empty() && self.more_button.is_none();
        self.root.setHidden(!self.shown || empty);
    }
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

    // Submenu: customize which 4 buttons stay pinned on the outer glass capsule.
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
        } else if pinned_count >= MAX_PINNED_BUTTONS {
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
    let reset_inline = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(reset_action)]),
        mtm,
    );

    let mut customize_children = toggle_actions;
    customize_children.push(Retained::into_super(reset_inline));

    let customize_icon = system_image("slider.horizontal.2.square.on.square").ok();
    let customize_submenu = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str("自定义顶栏按钮"),
        customize_icon.as_deref(),
        None,
        UIMenuOptions::empty(),
        &NSArray::from_retained_slice(&customize_children),
        mtm,
    );

    let customize_section = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(customize_submenu)]),
        mtm,
    );
    top_sections.push(Retained::into_super(customize_section));

    UIMenu::menuWithChildren(&NSArray::from_retained_slice(&top_sections), mtm)
}

struct DrawerButton {
    id: String,
    button: Retained<UIButton>,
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
            mark: None,
            dot: None,
        }
    }

    fn present(&mut self, bar_item: &BarItem, mtm: MainThreadMarker) {
        let title = NSString::from_str(display_title(&bar_item.item));
        self.button
            .setConfiguration(Some(&configuration(bar_item, mtm)));
        self.button.setSelected(bar_item.item.open);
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

fn configuration(bar_item: &BarItem, mtm: MainThreadMarker) -> Retained<UIButtonConfiguration> {
    let configuration = if bar_item.item.open {
        UIButtonConfiguration::tintedButtonConfiguration(mtm)
    } else {
        UIButtonConfiguration::plainButtonConfiguration(mtm)
    };
    configuration.setImage(Some(&bar_item.image));
    configuration.setPreferredSymbolConfigurationForImage(Some(
        &UIImageSymbolConfiguration::configurationWithPointSize_weight(
            SYMBOL_POINT_SIZE,
            UIImageSymbolWeight::Medium,
        ),
    ));
    configuration.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
    if bar_item.item.mark == Some(DrawerBarMark::Alert) {
        configuration.setBaseForegroundColor(Some(&UIColor::systemRedColor()));
    } else if !bar_item.item.open {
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
