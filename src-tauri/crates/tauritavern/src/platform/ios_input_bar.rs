//! Native iOS 26+ Liquid Glass 4-state bottom input island with collapsible wand submenu.
use std::f64::consts::FRAC_PI_4;
use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::{CGAffineTransform, CGRect, CGSize};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString, NSUserDefaults};
use objc2_ui_kit::{
    NSLayoutConstraint, NSObjectUIAccessibility, UIAction, UIButton, UIButtonConfiguration,
    UIButtonConfigurationCornerStyle, UIColor, UIContextMenuConfigurationElementOrder,
    UICornerConfiguration, UIEdgeInsets, UIFont, UIGlassEffect, UIGlassEffectStyle, UIImage,
    UIImageSymbolConfiguration, UIImageSymbolWeight, UILabel, UILayoutConstraintAxis,
    UILayoutPriorityDefaultHigh, UIMenu, UIMenuElement, UIMenuElementAttributes,
    UIMenuElementState, UIMenuOptions, UIScrollViewDelegate, UIStackView, UIStackViewAlignment,
    UIStackViewDistribution, UIStatusBarStyle, UITextView, UITextViewDelegate,
    UIUserInterfaceStyle, UIView, UIVisualEffectView,
};
use tauri::WebviewWindow;
use tt_contracts::window_layout::{NativeInputBarState, NativeWandMenuItem};
use tt_domain::errors::DomainError;

const WAND_PIN_PREF_KEY: &str = "tt.ios.input_bar.pin_wand";
const INPUT_SIDE_MARGIN: f64 = 12.0;
const INPUT_BOTTOM_GAP: f64 = 8.0;
const CAPSULE_MAX_RADIUS: f64 = 24.0;
const ACTION_BTN_SIZE: f64 = 36.0;
const SYMBOL_POINT_SIZE: f64 = 17.0;
const SINGLE_TEXT_HEIGHT: f64 = 34.0;
const MAX_TEXT_HEIGHT: f64 = 116.0;

fn load_wand_pinned() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults.boolForKey(&NSString::from_str(WAND_PIN_PREF_KEY))
}

fn save_wand_pinned(pinned: bool) {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults.setBool_forKey(pinned, &NSString::from_str(WAND_PIN_PREF_KEY));
}

fn system_image(name: &str) -> Result<Retained<UIImage>, DomainError> {
    UIImage::systemImageNamed(&NSString::from_str(name))
        .ok_or_else(|| DomainError::InternalError(format!("SF Symbol {name} is unavailable")))
}

fn rotation_transform(angle_radians: f64) -> CGAffineTransform {
    let (sin_a, cos_a) = angle_radians.sin_cos();
    CGAffineTransform {
        a: cos_a,
        b: sin_a,
        c: -sin_a,
        d: cos_a,
        tx: 0.0,
        ty: 0.0,
    }
}

fn identity_transform() -> CGAffineTransform {
    CGAffineTransform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    }
}

define_class!(
    #[unsafe(super(UIButton))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct PlusMenuButton;

    unsafe impl NSObjectProtocol for PlusMenuButton {}

    impl PlusMenuButton {
        #[unsafe(method(contextMenuInteraction:willDisplayMenuForConfiguration:animator:))]
        fn will_display_menu(
            &self,
            interaction: Option<&AnyObject>,
            configuration: Option<&AnyObject>,
            animator: Option<&AnyObject>,
        ) {
            let selector = sel!(contextMenuInteraction:willDisplayMenuForConfiguration:animator:);
            if UIButton::class().instance_method(selector).is_some() {
                let _: () = unsafe {
                    msg_send![
                        super(self),
                        contextMenuInteraction: interaction,
                        willDisplayMenuForConfiguration: configuration,
                        animator: animator
                    ]
                };
            }
            if let Some(image_view) = self.imageView() {
                let mtm = self.mtm();
                let anim = RcBlock::new(move || {
                    image_view.setTransform(rotation_transform(FRAC_PI_4));
                });
                UIView::animateWithDuration_animations(0.2, &anim, mtm);
            }
        }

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
            if let Some(image_view) = self.imageView() {
                let mtm = self.mtm();
                let anim = RcBlock::new(move || {
                    image_view.setTransform(identity_transform());
                });
                UIView::animateWithDuration_animations(0.2, &anim, mtm);
            }
        }
    }
);

impl PlusMenuButton {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(allocated), initWithFrame: CGRect::ZERO] }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct InputTextDelegate;

    unsafe impl NSObjectProtocol for InputTextDelegate {}

    unsafe impl UIScrollViewDelegate for InputTextDelegate {}

    unsafe impl UITextViewDelegate for InputTextDelegate {
        #[unsafe(method(textViewDidChange:))]
        fn text_view_did_change(&self, _text_view: &UITextView) {
            DispatchQueue::main().exec_async(|| {
                super::ios_window_layout::on_native_input_text_changed();
            });
        }
    }
);

impl InputTextDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(allocated), init] }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionButtonVisual {
    ContinueRightArrow,
    SendUpArrow,
    StopGenerating,
}

pub(super) struct NativeInputBar {
    capsule: Retained<UIVisualEffectView>,
    plus_button: Retained<PlusMenuButton>,
    wand_button: Retained<UIButton>,
    text_view: Retained<UITextView>,
    placeholder_label: Retained<UILabel>,
    action_button: Retained<UIButton>,
    _delegate: Retained<InputTextDelegate>,
    single_constraints: Retained<NSArray<NSLayoutConstraint>>,
    expanded_constraints: Retained<NSArray<NSLayoutConstraint>>,
    text_height_constraint: Retained<NSLayoutConstraint>,
    expanded: bool,
    generating: bool,
    visible: bool,
    wand_pinned: bool,
    wand_items: Vec<NativeWandMenuItem>,
    action_visual: ActionButtonVisual,
    syncing_from_web: bool,
    window: WebviewWindow,
}

impl NativeInputBar {
    pub fn install(host: &UIView, window: WebviewWindow) -> Self {
        let mtm = host.mtm();
        let safe = host.safeAreaLayoutGuide();
        let keyboard = host.keyboardLayoutGuide();

        let glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
        glass.setInteractive(true);
        let capsule =
            UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm), Some(&glass));
        capsule.setCornerConfiguration(&UICornerConfiguration::capsuleConfigurationWithMaximumRadius(
            CAPSULE_MAX_RADIUS,
        ));
        capsule.setTranslatesAutoresizingMaskIntoConstraints(false);
        host.addSubview(&capsule);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                capsule
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&safe.leadingAnchor(), INPUT_SIDE_MARGIN),
                capsule
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&safe.trailingAnchor(), -INPUT_SIDE_MARGIN),
                capsule
                    .bottomAnchor()
                    .constraintEqualToAnchor_constant(&keyboard.topAnchor(), -INPUT_BOTTOM_GAP),
            ]),
            mtm,
        );

        let content = capsule.contentView();

        // Left action stack: "+" menu button + optional pinned wand button.
        let wand_pinned = load_wand_pinned();
        let plus_button = PlusMenuButton::new(mtm);
        let plus_config = UIButtonConfiguration::plainButtonConfiguration(mtm);
        if let Ok(plus_img) = system_image("plus") {
            plus_config.setImage(Some(&plus_img));
        }
        plus_config.setPreferredSymbolConfigurationForImage(Some(
            &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                SYMBOL_POINT_SIZE,
                UIImageSymbolWeight::Medium,
            ),
        ));
        plus_config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
        plus_config.setBaseForegroundColor(Some(&UIColor::labelColor()));
        plus_button.setConfiguration(Some(&plus_config));
        plus_button.setShowsMenuAsPrimaryAction(true);
        plus_button.setPreferredMenuElementOrder(UIContextMenuConfigurationElementOrder::Fixed);
        plus_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        plus_button.setAccessibilityLabel(Some(&NSString::from_str("聊天选项与扩展工具")), mtm);

        let wand_config = UIButtonConfiguration::plainButtonConfiguration(mtm);
        if let Ok(wand_img) = system_image("wand.and.stars") {
            wand_config.setImage(Some(&wand_img));
        }
        wand_config.setPreferredSymbolConfigurationForImage(Some(
            &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                SYMBOL_POINT_SIZE,
                UIImageSymbolWeight::Medium,
            ),
        ));
        wand_config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
        wand_config.setBaseForegroundColor(Some(&UIColor::labelColor()));
        let wand_button = UIButton::buttonWithConfiguration_primaryAction(&wand_config, None);
        wand_button.setShowsMenuAsPrimaryAction(true);
        wand_button.setPreferredMenuElementOrder(UIContextMenuConfigurationElementOrder::Fixed);
        wand_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        wand_button.setHidden(!wand_pinned);
        wand_button.setAccessibilityLabel(Some(&NSString::from_str("魔棒扩展菜单")), mtm);

        let left_stack =
            UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        left_stack.setAxis(UILayoutConstraintAxis::Horizontal);
        left_stack.setAlignment(UIStackViewAlignment::Center);
        left_stack.setDistribution(UIStackViewDistribution::Fill);
        left_stack.setSpacing(4.0);
        left_stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        left_stack.addArrangedSubview(&plus_button);
        left_stack.addArrangedSubview(&wand_button);
        content.addSubview(&left_stack);

        // TextView + placeholder label.
        let text_view = UITextView::new(mtm);
        text_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        text_view.setBackgroundColor(Some(&UIColor::clearColor()));
        let font = UIFont::systemFontOfSize(15.0);
        text_view.setFont(Some(&font));
        text_view.setTextColor(Some(&UIColor::labelColor()));
        text_view.setTextContainerInset(UIEdgeInsets {
            top: 7.0,
            left: 2.0,
            bottom: 7.0,
            right: 2.0,
        });
        text_view.setScrollEnabled(false);
        let delegate = InputTextDelegate::new(mtm);
        unsafe {
            text_view.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        }
        content.addSubview(&text_view);

        let placeholder_label = UILabel::new(mtm);
        placeholder_label.setTranslatesAutoresizingMaskIntoConstraints(false);
        placeholder_label.setText(Some(&NSString::from_str("输入想发送的消息，或输入 /? 获取帮助")));
        unsafe {
            placeholder_label.setFont(Some(&font));
            placeholder_label.setTextColor(Some(&UIColor::placeholderTextColor()));
        }
        placeholder_label.setNumberOfLines(1);
        placeholder_label.setUserInteractionEnabled(false);
        content.addSubview(&placeholder_label);

        // Right circular primary action button: -> (empty) / up arrow (has text) / stop (generating).
        let primary_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(move |_action: NonNull<UIAction>| {
                DispatchQueue::main().exec_async(|| {
                    super::ios_window_layout::on_native_input_primary_action();
                });
            });
        let primary_action =
            unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&primary_handler), mtm) };
        let initial_action_config = action_button_configuration(ActionButtonVisual::ContinueRightArrow, mtm);
        let action_button = UIButton::buttonWithConfiguration_primaryAction(
            &initial_action_config,
            Some(&primary_action),
        );
        action_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(&action_button);

        // Fixed size constraints for buttons and placeholder overlay.
        let text_height_constraint = text_view
            .heightAnchor()
            .constraintEqualToConstant(SINGLE_TEXT_HEIGHT);
        text_height_constraint.setPriority(UILayoutPriorityDefaultHigh);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                plus_button
                    .widthAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                plus_button
                    .heightAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                wand_button
                    .widthAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                wand_button
                    .heightAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                action_button
                    .widthAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                action_button
                    .heightAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                placeholder_label
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&text_view.leadingAnchor(), 7.0),
                placeholder_label
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor_constant(&text_view.trailingAnchor(), -6.0),
                placeholder_label
                    .topAnchor()
                    .constraintEqualToAnchor_constant(&text_view.topAnchor(), 7.0),
                text_height_constraint.clone(),
            ]),
            mtm,
        );

        let single_constraints = NSArray::from_retained_slice(&[
            left_stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 6.0),
            left_stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            action_button
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -6.0),
            action_button
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            text_view
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&left_stack.trailingAnchor(), 4.0),
            text_view
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&action_button.leadingAnchor(), -4.0),
            text_view
                .topAnchor()
                .constraintEqualToAnchor_constant(&content.topAnchor(), 7.0),
            text_view
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&content.bottomAnchor(), -7.0),
        ]);

        let expanded_constraints = NSArray::from_retained_slice(&[
            text_view
                .topAnchor()
                .constraintEqualToAnchor_constant(&content.topAnchor(), 10.0),
            text_view
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 12.0),
            text_view
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -12.0),
            left_stack
                .topAnchor()
                .constraintEqualToAnchor_constant(&text_view.bottomAnchor(), 6.0),
            left_stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 8.0),
            left_stack
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&content.bottomAnchor(), -8.0),
            action_button
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -8.0),
            action_button
                .centerYAnchor()
                .constraintEqualToAnchor(&left_stack.centerYAnchor()),
        ]);

        NSLayoutConstraint::activateConstraints(&single_constraints, mtm);

        let bar = Self {
            capsule,
            plus_button,
            wand_button,
            text_view,
            placeholder_label,
            action_button,
            _delegate: delegate,
            single_constraints,
            expanded_constraints,
            text_height_constraint,
            expanded: false,
            generating: false,
            visible: true,
            wand_pinned,
            wand_items: Vec::new(),
            action_visual: ActionButtonVisual::ContinueRightArrow,
            syncing_from_web: false,
            window,
        };
        bar.rebuild_menus();
        bar.update_visibility();
        bar
    }

    pub fn set_status_bar_style(&self, style: UIStatusBarStyle) {
        let interface_style = match style {
            UIStatusBarStyle::DarkContent => UIUserInterfaceStyle::Light,
            UIStatusBarStyle::LightContent => UIUserInterfaceStyle::Dark,
            _ => UIUserInterfaceStyle::Unspecified,
        };
        self.capsule.setOverrideUserInterfaceStyle(interface_style);
    }

    pub fn apply_state(&mut self, state: NativeInputBarState) {
        if !state.placeholder.trim().is_empty() {
            self.placeholder_label
                .setText(Some(&NSString::from_str(&state.placeholder)));
        }
        self.generating = state.generating;
        self.visible = state.visible;
        let wand_changed = self.wand_items != state.wand_items;
        if wand_changed {
            self.wand_items = state.wand_items;
        }

        if let Some(incoming_text) = state.text {
            let current = self.text_view.text().to_string();
            if current != incoming_text {
                self.syncing_from_web = true;
                self.text_view
                    .setText(Some(&NSString::from_str(&incoming_text)));
                self.syncing_from_web = false;
                self.update_layout_for_text(&incoming_text);
            }
        }

        self.refresh_action_button();
        if wand_changed {
            self.rebuild_menus();
        }
        self.update_visibility();
    }

    pub fn handle_text_changed(&mut self) {
        let text = self.text_view.text().to_string();
        self.update_layout_for_text(&text);
        self.refresh_action_button();
        if !self.syncing_from_web {
            emit_text(&self.window, &text);
        }
    }

    pub fn handle_primary_action(&mut self) {
        if self.generating {
            emit_action(&self.window, "stop");
            return;
        }
        let text = self.text_view.text().to_string();
        if text.trim().is_empty() {
            emit_action(&self.window, "continue");
            return;
        }
        emit_send(&self.window, &text);
        self.syncing_from_web = true;
        self.text_view.setText(Some(&NSString::from_str("")));
        self.syncing_from_web = false;
        self.update_layout_for_text("");
        self.refresh_action_button();
    }

    pub fn toggle_wand_pinned(&mut self) {
        self.wand_pinned = !self.wand_pinned;
        save_wand_pinned(self.wand_pinned);
        self.wand_button.setHidden(!self.wand_pinned);
        self.rebuild_menus();
        let text = self.text_view.text().to_string();
        self.update_layout_for_text(&text);
    }

    fn update_layout_for_text(&mut self, text: &str) {
        let mtm = self.capsule.mtm();
        self.placeholder_label.setHidden(!text.is_empty());

        // Rule: once expanded into the 2-row card, NEVER shrink back until completely empty.
        let next_expanded = if text.is_empty() {
            false
        } else if self.expanded {
            true
        } else if text.contains('\n') {
            true
        } else {
            let current_width = self.text_view.bounds().size.width;
            let single_avail = if current_width > 80.0 {
                current_width
            } else if self.wand_pinned {
                184.0
            } else {
                224.0
            };
            let single_line_fit = self
                .text_view
                .sizeThatFits(CGSize::new(f64::MAX, SINGLE_TEXT_HEIGHT));
            let wrapped_fit = self
                .text_view
                .sizeThatFits(CGSize::new(single_avail, f64::MAX));
            wrapped_fit.height > SINGLE_TEXT_HEIGHT + 6.0
                || single_line_fit.width >= single_avail * 0.84
        };

        if next_expanded != self.expanded {
            self.expanded = next_expanded;
            if next_expanded {
                NSLayoutConstraint::deactivateConstraints(&self.single_constraints, mtm);
                NSLayoutConstraint::activateConstraints(&self.expanded_constraints, mtm);
            } else {
                NSLayoutConstraint::deactivateConstraints(&self.expanded_constraints, mtm);
                NSLayoutConstraint::activateConstraints(&self.single_constraints, mtm);
            }
        }

        if self.expanded {
            let avail_width = (self.capsule.bounds().size.width - 24.0).max(240.0);
            let needed = self
                .text_view
                .sizeThatFits(CGSize::new(avail_width, f64::MAX))
                .height;
            let clamped = needed.clamp(38.0, MAX_TEXT_HEIGHT);
            self.text_height_constraint.setConstant(clamped);
            self.text_view.setScrollEnabled(needed > MAX_TEXT_HEIGHT);
        } else {
            self.text_height_constraint.setConstant(SINGLE_TEXT_HEIGHT);
            self.text_view.setScrollEnabled(false);
        }

        if let Some(superview) = self.capsule.superview() {
            let anim = RcBlock::new(move || {
                superview.layoutIfNeeded();
            });
            UIView::animateWithDuration_animations(0.2, &anim, mtm);
        }
    }

    fn refresh_action_button(&mut self) {
        let has_text = !self.text_view.text().to_string().trim().is_empty();
        let next_visual = if self.generating {
            ActionButtonVisual::StopGenerating
        } else if has_text {
            ActionButtonVisual::SendUpArrow
        } else {
            ActionButtonVisual::ContinueRightArrow
        };
        if next_visual == self.action_visual {
            return;
        }
        self.action_visual = next_visual;
        let mtm = self.capsule.mtm();
        let config = action_button_configuration(next_visual, mtm);
        self.action_button.setConfiguration(Some(&config));
        let label = match next_visual {
            ActionButtonVisual::ContinueRightArrow => "AI 续写",
            ActionButtonVisual::SendUpArrow => "发送消息",
            ActionButtonVisual::StopGenerating => "停止生成",
        };
        self.action_button
            .setAccessibilityLabel(Some(&NSString::from_str(label)), mtm);
    }

    fn rebuild_menus(&self) {
        let mtm = self.capsule.mtm();
        let menu = build_plus_menu(&self.wand_items, self.wand_pinned, &self.window, mtm);
        self.plus_button.setMenu(Some(&menu));
        let wand_children =
            build_wand_menu_children(&self.wand_items, self.wand_pinned, &self.window, mtm);
        let wand_menu = UIMenu::menuWithChildren(&NSArray::from_retained_slice(&wand_children), mtm);
        self.wand_button.setMenu(Some(&wand_menu));
    }

    fn update_visibility(&self) {
        self.capsule.setHidden(!self.visible);
    }
}

fn action_button_configuration(
    visual: ActionButtonVisual,
    mtm: MainThreadMarker,
) -> Retained<UIButtonConfiguration> {
    let config = match visual {
        ActionButtonVisual::ContinueRightArrow => UIButtonConfiguration::plainButtonConfiguration(mtm),
        ActionButtonVisual::SendUpArrow | ActionButtonVisual::StopGenerating => {
            UIButtonConfiguration::filledButtonConfiguration(mtm)
        }
    };
    let symbol_name = match visual {
        ActionButtonVisual::ContinueRightArrow => "arrow.right",
        ActionButtonVisual::SendUpArrow => "arrow.up",
        ActionButtonVisual::StopGenerating => "stop.fill",
    };
    if let Ok(image) = system_image(symbol_name) {
        config.setImage(Some(&image));
    }
    config.setPreferredSymbolConfigurationForImage(Some(
        &UIImageSymbolConfiguration::configurationWithPointSize_weight(
            SYMBOL_POINT_SIZE,
            UIImageSymbolWeight::Semibold,
        ),
    ));
    config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
    match visual {
        ActionButtonVisual::ContinueRightArrow => {
            config.setBaseForegroundColor(Some(&UIColor::secondaryLabelColor()));
        }
        ActionButtonVisual::SendUpArrow => {
            config.setBaseBackgroundColor(Some(&UIColor::systemBlueColor()));
        }
        ActionButtonVisual::StopGenerating => {
            config.setBaseBackgroundColor(Some(&UIColor::systemRedColor()));
        }
    }
    config
}

fn menu_action(
    title: &str,
    sf_symbol: &str,
    action_id: &str,
    destructive: bool,
    window: &WebviewWindow,
    mtm: MainThreadMarker,
) -> Retained<UIMenuElement> {
    let win = window.clone();
    let id = action_id.to_owned();
    let handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
        RcBlock::new(move |_action: NonNull<UIAction>| emit_action(&win, &id));
    let image = system_image(sf_symbol).ok();
    let action = unsafe {
        UIAction::actionWithTitle_image_identifier_handler(
            &NSString::from_str(title),
            image.as_deref(),
            None,
            RcBlock::as_ptr(&handler),
            mtm,
        )
    };
    if destructive {
        action.setAttributes(UIMenuElementAttributes::Destructive);
    }
    Retained::into_super(action)
}

fn wand_sf_symbol(icon_hint: Option<&str>) -> &'static str {
    match icon_hint.unwrap_or("") {
        "fa-paperclip" => "paperclip",
        "fa-book-open-reader" | "fa-database" => "books.vertical",
        "fa-image" | "fa-images" => "photo",
        "fa-paintbrush" | "fa-palette" => "paintbrush",
        "fa-language" => "character.book.closed",
        "fa-keyboard" => "keyboard",
        "fa-radio" | "fa-volume-high" => "speaker.wave.2",
        "fa-circle-play" | "fa-play" => "play.circle",
        "fa-stop-circle" | "fa-stop" => "stop.circle",
        "fa-sd-card" => "photo.on.rectangle",
        "fa-dice" | "fa-dice-d20" => "dice",
        "fa-1" | "fa-calculator" => "number",
        "fa-magnifying-glass" => "magnifyingglass",
        "fa-note-sticky" | "fa-book" => "note.text",
        "fa-chess" => "checkerboard.rectangle",
        "fa-bullseye" => "target",
        "fa-gear" | "fa-sliders" => "gearshape",
        "fa-display" | "fa-desktop" => "macwindow",
        "fa-sparkles" => "sparkles",
        _ => "wand.and.stars",
    }
}

fn build_wand_menu_children(
    wand_items: &[NativeWandMenuItem],
    wand_pinned: bool,
    window: &WebviewWindow,
    mtm: MainThreadMarker,
) -> Vec<Retained<UIMenuElement>> {
    let mut actions: Vec<Retained<UIMenuElement>> = Vec::new();
    if wand_items.is_empty() {
        let noop_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
            RcBlock::new(|_action: NonNull<UIAction>| {});
        let empty_icon = system_image("sparkles").ok();
        let empty_action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &NSString::from_str("暂无已启用的扩展工具"),
                empty_icon.as_deref(),
                None,
                RcBlock::as_ptr(&noop_handler),
                mtm,
            )
        };
        empty_action.setAttributes(UIMenuElementAttributes::Disabled);
        actions.push(Retained::into_super(empty_action));
        actions.push(menu_action(
            "打开原扩展菜单",
            "wand.and.stars",
            "wand",
            false,
            window,
            mtm,
        ));
    } else {
        for item in wand_items {
            let win = window.clone();
            let item_id = item.id.clone();
            let handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
                RcBlock::new(move |_action: NonNull<UIAction>| emit_wand_item(&win, &item_id));
            let image = system_image(wand_sf_symbol(item.icon_hint.as_deref())).ok();
            let action = unsafe {
                UIAction::actionWithTitle_image_identifier_handler(
                    &NSString::from_str(&item.title),
                    image.as_deref(),
                    None,
                    RcBlock::as_ptr(&handler),
                    mtm,
                )
            };
            actions.push(Retained::into_super(action));
        }
    }

    let items_inline = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&actions),
        mtm,
    );

    let pin_handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
        RcBlock::new(move |_action: NonNull<UIAction>| {
            DispatchQueue::main().exec_async(|| {
                super::ios_window_layout::toggle_wand_pinned();
            });
        });
    let pin_icon = system_image("pin").ok();
    let pin_action = unsafe {
        UIAction::actionWithTitle_image_identifier_handler(
            &NSString::from_str("在底栏独立显示魔棒"),
            pin_icon.as_deref(),
            None,
            RcBlock::as_ptr(&pin_handler),
            mtm,
        )
    };
    if wand_pinned {
        pin_action.setState(UIMenuElementState::On);
    }
    let pin_inline = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(pin_action)]),
        mtm,
    );

    vec![
        Retained::into_super(items_inline),
        Retained::into_super(pin_inline),
    ]
}

fn build_plus_menu(
    wand_items: &[NativeWandMenuItem],
    wand_pinned: bool,
    window: &WebviewWindow,
    mtm: MainThreadMarker,
) -> Retained<UIMenu> {
    let group1 = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[
            menu_action("添加附件 / 发图", "paperclip", "attach", false, window, mtm),
            menu_action("作者注释", "note.text", "author_note", false, window, mtm),
            menu_action("保存检查点", "flag", "bookmark", false, window, mtm),
        ]),
        mtm,
    );

    let group2 = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[
            menu_action("重生成", "arrow.clockwise", "regenerate", false, window, mtm),
            menu_action("AI 续写", "arrow.right", "continue", false, window, mtm),
            menu_action("AI 代写", "person.fill.questionmark", "impersonate", false, window, mtm),
            menu_action("删除消息", "trash", "delete", true, window, mtm),
        ]),
        mtm,
    );

    let group3 = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[
            menu_action("开始新对话", "square.and.pencil", "new_chat", false, window, mtm),
            menu_action("管理聊天记录", "bubble.left.and.bubble.right", "manage_chats", false, window, mtm),
        ]),
        mtm,
    );

    // Bottommost submenu: "魔棒 · 扩展工具 >" directly listing extension items (Apple Notes chevron style).
    let wand_icon = system_image("wand.and.stars").ok();
    let wand_children = build_wand_menu_children(wand_items, wand_pinned, window, mtm);
    let wand_submenu = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str("魔棒 · 扩展工具"),
        wand_icon.as_deref(),
        None,
        UIMenuOptions::empty(),
        &NSArray::from_retained_slice(&wand_children),
        mtm,
    );
    let wand_section = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str(""),
        None,
        None,
        UIMenuOptions::DisplayInline,
        &NSArray::from_retained_slice(&[Retained::into_super(wand_submenu)]),
        mtm,
    );

    UIMenu::menuWithChildren(
        &NSArray::from_retained_slice(&[
            Retained::into_super(group1),
            Retained::into_super(group2),
            Retained::into_super(group3),
            Retained::into_super(wand_section),
        ]),
        mtm,
    )
}

fn emit_text(window: &WebviewWindow, text: &str) {
    let detail = serde_json::json!({ "text": text });
    if let Err(error) = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('tt-input-bar-text',{{detail:{detail}}}));"
    )) {
        tracing::warn!("Emit native input bar text: {error}");
    }
}

fn emit_send(window: &WebviewWindow, text: &str) {
    let detail = serde_json::json!({ "action": "send", "text": text });
    if let Err(error) = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('tt-input-bar-action',{{detail:{detail}}}));"
    )) {
        tracing::warn!("Emit native input bar send: {error}");
    }
}

fn emit_action(window: &WebviewWindow, action: &str) {
    let detail = serde_json::json!({ "action": action });
    if let Err(error) = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('tt-input-bar-action',{{detail:{detail}}}));"
    )) {
        tracing::warn!("Emit native input bar action {action}: {error}");
    }
}

fn emit_wand_item(window: &WebviewWindow, item_id: &str) {
    let detail = serde_json::json!({ "action": "wand_item", "itemId": item_id });
    if let Err(error) = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('tt-input-bar-action',{{detail:{detail}}}));"
    )) {
        tracing::warn!("Emit native input bar wand item {item_id}: {error}");
    }
}
