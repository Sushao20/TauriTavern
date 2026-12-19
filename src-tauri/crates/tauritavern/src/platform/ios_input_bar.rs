//! Native iOS 26+ Liquid Glass 4-state bottom input island with collapsible wand submenu.
use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CGRect, CGSize};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString, NSUserDefaults};
use objc2_ui_kit::{
    NSLayoutConstraint, NSDirectionalEdgeInsets, NSObjectUIAccessibility, UIAction, UIButton,
    UIButtonConfiguration, UIButtonConfigurationCornerStyle, UIButtonConfigurationSize, UIColor,
    UIContextMenuConfigurationElementOrder, UICornerConfiguration, UIEdgeInsets, UIFont,
    UIGlassEffect, UIGlassEffectStyle, UIImage, UIImageSymbolConfiguration, UIImageSymbolWeight,
    UILabel, UILayoutConstraintAxis, UILayoutPriorityDefaultHigh, UILayoutPriorityRequired, UIMenu,
    UIMenuElement, UIMenuElementAttributes, UIMenuElementState, UIMenuOptions, UIScrollView,
    UIScrollViewContentInsetAdjustmentBehavior, UIScrollViewDelegate, UIStackView,
    UIStackViewAlignment, UIStackViewDistribution, UIStatusBarStyle, UITextView,
    UITextViewDelegate, UIUserInterfaceStyle, UIView, UIVisualEffectView,
};
use tauri::WebviewWindow;
use tt_contracts::window_layout::{
    LiquidGlassStyleConfig, NativeInputBarState, NativeQrItem, NativeWandMenuItem,
};
use tt_domain::errors::DomainError;

const WAND_PIN_PREF_KEY: &str = "tt.ios.input_bar.pin_wand";
const SIDE_MARGIN_PREF_KEY: &str = "tt.ios.style.side_margin";
const BOTTOM_SIDE_MARGIN_PREF_KEY: &str = "tt.ios.style.bottom_side_margin";
const RESTING_BOTTOM_PREF_KEY: &str = "tt.ios.style.resting_bottom_v2";
const BOTTOM_RADIUS_PREF_KEY: &str = "tt.ios.style.bottom_radius";
pub(super) const DEFAULT_SIDE_MARGIN: f64 = 20.0;
/// iPhone Air/17 series have a 62pt continuous display corner radius; with a 26pt capsule radius,
/// 36pt resting bottom/side inset yields concentric corners (36 + 26 = 62pt), matching ChatGPT iOS.
pub(super) const DEFAULT_BOTTOM_SIDE_MARGIN: f64 = 36.0;
pub(super) const DEFAULT_RESTING_BOTTOM: f64 = 36.0;
pub(super) const DEFAULT_BOTTOM_RADIUS: f64 = 26.0;
const INPUT_KEYBOARD_GAP: f64 = 8.0;
const ACTION_BTN_SIZE: f64 = 42.0;
const SYMBOL_POINT_SIZE: f64 = 19.5;
const SINGLE_TEXT_HEIGHT: f64 = 36.0;
const MAX_TEXT_HEIGHT: f64 = 128.0;
const QR_ROW_HEIGHT: f64 = 38.0;
const QR_PILL_HEIGHT: f64 = 34.0;
const QR_ROW_GAP: f64 = 8.0;
const QR_SYMBOL_POINT_SIZE: f64 = 12.5;

fn load_f64_pref(key: &str, default: f64, min: f64, max: f64) -> f64 {
    let defaults = NSUserDefaults::standardUserDefaults();
    let ns_key = NSString::from_str(key);
    if let Some(raw) = defaults.stringForKey(&ns_key) {
        if let Ok(parsed) = raw.to_string().trim().parse::<f64>() {
            if parsed.is_finite() {
                return parsed.clamp(min, max);
            }
        }
    }
    default
}

fn save_f64_pref(key: &str, value: f64) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let ns_key = NSString::from_str(key);
    let formatted = format!("{value:.1}");
    let ns_val = NSString::from_str(&formatted);
    let obj: &AnyObject = unsafe { &*((&*ns_val as *const NSString).cast::<AnyObject>()) };
    unsafe {
        defaults.setObject_forKey(Some(obj), &ns_key);
    }
}

pub(super) fn load_side_margin() -> f64 {
    load_f64_pref(SIDE_MARGIN_PREF_KEY, DEFAULT_SIDE_MARGIN, 10.0, 40.0)
}

pub(super) fn load_bottom_side_margin() -> f64 {
    load_f64_pref(
        BOTTOM_SIDE_MARGIN_PREF_KEY,
        DEFAULT_BOTTOM_SIDE_MARGIN,
        10.0,
        44.0,
    )
}

pub(super) fn load_resting_bottom() -> f64 {
    load_f64_pref(RESTING_BOTTOM_PREF_KEY, DEFAULT_RESTING_BOTTOM, 10.0, 48.0)
}

pub(super) fn load_bottom_radius() -> f64 {
    load_f64_pref(BOTTOM_RADIUS_PREF_KEY, DEFAULT_BOTTOM_RADIUS, 16.0, 30.0)
}

pub(super) fn save_style_metrics(
    side_margin: f64,
    bottom_side_margin: f64,
    resting_bottom: f64,
    bottom_radius: f64,
) -> (f64, f64, f64, f64) {
    let side = side_margin.clamp(10.0, 40.0);
    let bottom_side = bottom_side_margin.clamp(10.0, 44.0);
    let bottom = resting_bottom.clamp(10.0, 48.0);
    let radius = bottom_radius.clamp(16.0, 30.0);
    save_f64_pref(SIDE_MARGIN_PREF_KEY, side);
    save_f64_pref(BOTTOM_SIDE_MARGIN_PREF_KEY, bottom_side);
    save_f64_pref(RESTING_BOTTOM_PREF_KEY, bottom);
    save_f64_pref(BOTTOM_RADIUS_PREF_KEY, radius);
    (side, bottom_side, bottom, radius)
}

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

define_class!(
    #[unsafe(super(UIScrollView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct QrScrollView;

    unsafe impl NSObjectProtocol for QrScrollView {}

    impl QrScrollView {
        #[unsafe(method(touchesShouldCancelInContentView:))]
        fn touches_should_cancel_in_content_view(&self, _view: &UIView) -> bool {
            true
        }
    }
);

impl QrScrollView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(allocated), initWithFrame: CGRect::ZERO] }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionButtonVisual {
    ContinueRightArrow,
    SendUpArrow,
    StopGenerating,
}

pub(super) struct NativeInputBar {
    root_view: Retained<UIView>,
    input_box: Retained<UIView>,
    capsule: Retained<UIVisualEffectView>,
    input_leading_constraint: Retained<NSLayoutConstraint>,
    input_trailing_constraint: Retained<NSLayoutConstraint>,
    side_margin: f64,
    bottom_side_margin: f64,
    resting_bottom: f64,
    qr_scroll_view: Retained<UIScrollView>,
    qr_stack: Retained<UIStackView>,
    qr_height_constraint: Retained<NSLayoutConstraint>,
    qr_gap_constraint: Retained<NSLayoutConstraint>,
    qr_items: Vec<NativeQrItem>,
    qr_pills: Vec<Retained<UIVisualEffectView>>,
    menu_button: Retained<UIButton>,
    wand_button: Retained<UIButton>,
    text_view: Retained<UITextView>,
    placeholder_label: Retained<UILabel>,
    action_button: Retained<UIButton>,
    _delegate: Retained<InputTextDelegate>,
    single_constraints: Retained<NSArray<NSLayoutConstraint>>,
    expanded_constraints: Retained<NSArray<NSLayoutConstraint>>,
    text_height_constraint: Retained<NSLayoutConstraint>,
    bottom_constraint: Retained<NSLayoutConstraint>,
    expanded: bool,
    generating: bool,
    visible: bool,
    host_enabled: bool,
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

        let root_view = UIView::new(mtm);
        root_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        host.addSubview(&root_view);

        let bottom_constraint = root_view
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&keyboard.topAnchor(), -INPUT_KEYBOARD_GAP);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                root_view
                    .leadingAnchor()
                    .constraintEqualToAnchor(&safe.leadingAnchor()),
                root_view
                    .trailingAnchor()
                    .constraintEqualToAnchor(&safe.trailingAnchor()),
                bottom_constraint.clone(),
            ]),
            mtm,
        );

        // Horizontal Liquid Glass Quick Reply capsule row (iOS Home Screen search pill silhouette).
        let qr_scroll_view: Retained<UIScrollView> = Retained::into_super(QrScrollView::new(mtm));
        qr_scroll_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        qr_scroll_view.setContentInsetAdjustmentBehavior(
            UIScrollViewContentInsetAdjustmentBehavior::Never,
        );
        qr_scroll_view.setBackgroundColor(Some(&UIColor::clearColor()));
        qr_scroll_view.setShowsHorizontalScrollIndicator(false);
        qr_scroll_view.setShowsVerticalScrollIndicator(false);
        qr_scroll_view.setAlwaysBounceHorizontal(true);
        qr_scroll_view.setDelaysContentTouches(false);
        qr_scroll_view.setCanCancelContentTouches(true);
        let side_margin = load_side_margin();
        let bottom_side_margin = load_bottom_side_margin();
        let resting_bottom = load_resting_bottom();
        let bottom_radius = load_bottom_radius();

        qr_scroll_view.setContentInset(UIEdgeInsets {
            top: 0.0,
            left: bottom_side_margin,
            bottom: 0.0,
            right: bottom_side_margin,
        });
        qr_scroll_view.setHidden(true);
        root_view.addSubview(&qr_scroll_view);

        let qr_stack =
            UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        qr_stack.setAxis(UILayoutConstraintAxis::Horizontal);
        qr_stack.setAlignment(UIStackViewAlignment::Center);
        qr_stack.setDistribution(UIStackViewDistribution::Fill);
        qr_stack.setSpacing(8.0);
        qr_stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        qr_scroll_view.addSubview(&qr_stack);

        let qr_height_constraint = qr_scroll_view.heightAnchor().constraintEqualToConstant(0.0);
        let qr_content_guide = qr_scroll_view.contentLayoutGuide();
        let qr_frame_guide = qr_scroll_view.frameLayoutGuide();

        let input_box = UIView::new(mtm);
        input_box.setTranslatesAutoresizingMaskIntoConstraints(false);
        root_view.addSubview(&input_box);

        let qr_gap_constraint = input_box
            .topAnchor()
            .constraintEqualToAnchor_constant(&qr_scroll_view.bottomAnchor(), 0.0);

        let input_leading_constraint = input_box
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root_view.leadingAnchor(), bottom_side_margin);
        let input_trailing_constraint = input_box
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root_view.trailingAnchor(), -bottom_side_margin);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                qr_scroll_view
                    .topAnchor()
                    .constraintEqualToAnchor(&root_view.topAnchor()),
                qr_scroll_view
                    .leadingAnchor()
                    .constraintEqualToAnchor(&root_view.leadingAnchor()),
                qr_scroll_view
                    .trailingAnchor()
                    .constraintEqualToAnchor(&root_view.trailingAnchor()),
                qr_height_constraint.clone(),
                qr_stack
                    .topAnchor()
                    .constraintEqualToAnchor(&qr_content_guide.topAnchor()),
                qr_stack
                    .bottomAnchor()
                    .constraintEqualToAnchor(&qr_content_guide.bottomAnchor()),
                qr_stack
                    .leadingAnchor()
                    .constraintEqualToAnchor(&qr_content_guide.leadingAnchor()),
                qr_stack
                    .trailingAnchor()
                    .constraintEqualToAnchor(&qr_content_guide.trailingAnchor()),
                qr_stack
                    .heightAnchor()
                    .constraintEqualToAnchor(&qr_frame_guide.heightAnchor()),
                qr_gap_constraint.clone(),
                input_leading_constraint.clone(),
                input_trailing_constraint.clone(),
                input_box
                    .bottomAnchor()
                    .constraintEqualToAnchor(&root_view.bottomAnchor()),
            ]),
            mtm,
        );

        // Background non-interactive glass capsule so button menus pop out instead of morphing the whole bar.
        let glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
        glass.setInteractive(false);
        let capsule =
            UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm), Some(&glass));
        capsule.setCornerConfiguration(&UICornerConfiguration::capsuleConfigurationWithMaximumRadius(
            bottom_radius,
        ));
        capsule.setTranslatesAutoresizingMaskIntoConstraints(false);
        capsule.setUserInteractionEnabled(false);
        input_box.addSubview(&capsule);

        let content = UIView::new(mtm);
        content.setTranslatesAutoresizingMaskIntoConstraints(false);
        input_box.addSubview(&content);

        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                capsule
                    .topAnchor()
                    .constraintEqualToAnchor(&input_box.topAnchor()),
                capsule
                    .bottomAnchor()
                    .constraintEqualToAnchor(&input_box.bottomAnchor()),
                capsule
                    .leadingAnchor()
                    .constraintEqualToAnchor(&input_box.leadingAnchor()),
                capsule
                    .trailingAnchor()
                    .constraintEqualToAnchor(&input_box.trailingAnchor()),
                content
                    .topAnchor()
                    .constraintEqualToAnchor(&input_box.topAnchor()),
                content
                    .bottomAnchor()
                    .constraintEqualToAnchor(&input_box.bottomAnchor()),
                content
                    .leadingAnchor()
                    .constraintEqualToAnchor(&input_box.leadingAnchor()),
                content
                    .trailingAnchor()
                    .constraintEqualToAnchor(&input_box.trailingAnchor()),
            ]),
            mtm,
        );

        // Left action stack: ST 3-bar menu button + optional pinned wand button.
        let wand_pinned = load_wand_pinned();
        let menu_config = UIButtonConfiguration::plainButtonConfiguration(mtm);
        if let Ok(menu_img) = system_image("line.3.horizontal") {
            menu_config.setImage(Some(&menu_img));
        }
        menu_config.setPreferredSymbolConfigurationForImage(Some(
            &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                SYMBOL_POINT_SIZE,
                UIImageSymbolWeight::Medium,
            ),
        ));
        menu_config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
        menu_config.setBaseForegroundColor(Some(&UIColor::labelColor()));
        let menu_button = UIButton::buttonWithConfiguration_primaryAction(&menu_config, None);
        menu_button.setShowsMenuAsPrimaryAction(true);
        menu_button.setPreferredMenuElementOrder(UIContextMenuConfigurationElementOrder::Fixed);
        menu_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        menu_button.setAccessibilityLabel(Some(&NSString::from_str("选项与扩展")), mtm);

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
        wand_button.setAccessibilityLabel(Some(&NSString::from_str("扩展")), mtm);

        let left_stack =
            UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::new());
        left_stack.setAxis(UILayoutConstraintAxis::Horizontal);
        left_stack.setAlignment(UIStackViewAlignment::Center);
        left_stack.setDistribution(UIStackViewDistribution::Fill);
        left_stack.setSpacing(4.0);
        left_stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        left_stack.addArrangedSubview(&menu_button);
        left_stack.addArrangedSubview(&wand_button);
        content.addSubview(&left_stack);

        // TextView + placeholder label.
        let text_view = UITextView::new(mtm);
        text_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        text_view.setBackgroundColor(Some(&UIColor::clearColor()));
        let font = UIFont::systemFontOfSize(16.0);
        text_view.setFont(Some(&font));
        text_view.setTextColor(Some(&UIColor::labelColor()));
        text_view.setTextContainerInset(UIEdgeInsets {
            top: 8.0,
            left: 4.0,
            bottom: 8.0,
            right: 4.0,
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
                menu_button
                    .widthAnchor()
                    .constraintEqualToConstant(ACTION_BTN_SIZE),
                menu_button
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
                    .constraintEqualToAnchor_constant(&text_view.leadingAnchor(), 9.0),
                placeholder_label
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor_constant(&text_view.trailingAnchor(), -6.0),
                placeholder_label
                    .topAnchor()
                    .constraintEqualToAnchor_constant(&text_view.topAnchor(), 8.0),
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
                .constraintEqualToAnchor_constant(&content.topAnchor(), 8.0),
            text_view
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&content.bottomAnchor(), -8.0),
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
            root_view,
            input_box,
            capsule,
            input_leading_constraint,
            input_trailing_constraint,
            side_margin,
            bottom_side_margin,
            resting_bottom,
            qr_scroll_view,
            qr_stack,
            qr_height_constraint,
            qr_gap_constraint,
            qr_items: Vec::new(),
            qr_pills: Vec::new(),
            menu_button,
            wand_button,
            text_view,
            placeholder_label,
            action_button,
            _delegate: delegate,
            single_constraints,
            expanded_constraints,
            text_height_constraint,
            bottom_constraint,
            expanded: false,
            generating: false,
            visible: true,
            host_enabled: true,
            wand_pinned,
            wand_items: Vec::new(),
            action_visual: ActionButtonVisual::ContinueRightArrow,
            syncing_from_web: false,
            window,
        };
        bar.update_bottom_inset(host);
        bar.rebuild_menus();
        bar.update_visibility();
        bar
    }

    pub fn update_bottom_inset(&self, host: &UIView) {
        let safe_bottom = host.safeAreaInsets().bottom;
        let keyboard_height = host.keyboardLayoutGuide().layoutFrame().size.height;
        let keyboard_open = keyboard_height > safe_bottom + 4.0;
        let target_bottom = if keyboard_open {
            -INPUT_KEYBOARD_GAP
        } else {
            safe_bottom - self.resting_bottom
        };
        if (self.bottom_constraint.constant() - target_bottom).abs() > 0.5 {
            self.bottom_constraint.setConstant(target_bottom);
        }
        let target_side = if keyboard_open {
            self.side_margin.min(self.bottom_side_margin)
        } else {
            self.bottom_side_margin
        };
        if (self.input_leading_constraint.constant() - target_side).abs() > 0.5 {
            self.input_leading_constraint.setConstant(target_side);
            self.input_trailing_constraint.setConstant(-target_side);
            self.qr_scroll_view.setContentInset(UIEdgeInsets {
                top: 0.0,
                left: target_side,
                bottom: 0.0,
                right: target_side,
            });
        }
    }

    pub fn apply_style_config(&mut self, style: &LiquidGlassStyleConfig, host: &UIView) {
        let side = style.side_margin.clamp(10.0, 40.0);
        let bottom_side = style.bottom_side_margin.clamp(10.0, 44.0);
        let bottom = style.resting_bottom.clamp(10.0, 48.0);
        let radius = style.bottom_radius.clamp(16.0, 30.0);
        self.side_margin = side;
        self.bottom_side_margin = bottom_side;
        self.resting_bottom = bottom;
        self.capsule.setCornerConfiguration(
            &UICornerConfiguration::capsuleConfigurationWithMaximumRadius(radius),
        );
        self.update_bottom_inset(host);
        self.root_view.setNeedsLayout();
        self.qr_scroll_view.setNeedsLayout();
    }

    pub fn animate_layout_if_needed(&self) {
        let mtm = self.root_view.mtm();
        if let Some(superview) = self.root_view.superview() {
            let anim = RcBlock::new(move || {
                superview.layoutIfNeeded();
            });
            UIView::animateWithDuration_animations(0.2, &anim, mtm);
        }
    }

    pub fn set_status_bar_style(&self, style: UIStatusBarStyle) {
        let interface_style = match style {
            UIStatusBarStyle::DarkContent => UIUserInterfaceStyle::Light,
            UIStatusBarStyle::LightContent => UIUserInterfaceStyle::Dark,
            _ => UIUserInterfaceStyle::Unspecified,
        };
        self.root_view.setOverrideUserInterfaceStyle(interface_style);
    }

    pub fn set_host_enabled(&mut self, enabled: bool) {
        if self.host_enabled == enabled {
            return;
        }
        self.host_enabled = enabled;
        self.update_visibility();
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
        let qr_changed = self.qr_items != state.qr_items;
        if qr_changed {
            self.qr_items = state.qr_items;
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
        if qr_changed {
            self.rebuild_qr_bar();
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
        let mtm = self.root_view.mtm();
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
            let avail_width = (self.input_box.bounds().size.width - 24.0).max(240.0);
            let needed = self
                .text_view
                .sizeThatFits(CGSize::new(avail_width, f64::MAX))
                .height;
            let clamped = needed.clamp(40.0, MAX_TEXT_HEIGHT);
            self.text_height_constraint.setConstant(clamped);
            self.text_view.setScrollEnabled(needed > MAX_TEXT_HEIGHT);
        } else {
            self.text_height_constraint.setConstant(SINGLE_TEXT_HEIGHT);
            self.text_view.setScrollEnabled(false);
        }

        // Defer layoutIfNeeded() until after RefCell::borrow_mut() on `input_bar` is released;
        // synchronous superview.layoutIfNeeded() re-enters WindowHost::layoutSubviews and panics.
        self.root_view.setNeedsLayout();
        if let Some(superview) = self.root_view.superview() {
            superview.setNeedsLayout();
        }
        DispatchQueue::main().exec_async(|| {
            super::ios_window_layout::animate_input_bar_layout();
        });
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
        let mtm = self.root_view.mtm();
        let config = action_button_configuration(next_visual, mtm);
        self.action_button.setConfiguration(Some(&config));
        let label = match next_visual {
            ActionButtonVisual::ContinueRightArrow => "继续",
            ActionButtonVisual::SendUpArrow => "发送消息",
            ActionButtonVisual::StopGenerating => "停止生成",
        };
        self.action_button
            .setAccessibilityLabel(Some(&NSString::from_str(label)), mtm);
    }

    fn rebuild_menus(&self) {
        let mtm = self.root_view.mtm();
        let menu = build_plus_menu(&self.wand_items, self.wand_pinned, &self.window, mtm);
        self.menu_button.setMenu(Some(&menu));
        let wand_children =
            build_wand_menu_children(&self.wand_items, self.wand_pinned, &self.window, mtm);
        let wand_menu = UIMenu::menuWithChildren(&NSArray::from_retained_slice(&wand_children), mtm);
        self.wand_button.setMenu(Some(&wand_menu));
    }

    fn rebuild_qr_bar(&mut self) {
        let mtm = self.root_view.mtm();
        for pill in self.qr_pills.drain(..) {
            self.qr_stack.removeArrangedSubview(&pill);
            pill.removeFromSuperview();
        }

        if self.qr_items.is_empty() {
            self.qr_scroll_view.setHidden(true);
            self.qr_height_constraint.setConstant(0.0);
            self.qr_gap_constraint.setConstant(0.0);
            self.qr_scroll_view.setNeedsLayout();
            self.root_view.setNeedsLayout();
            return;
        }

        for item in &self.qr_items {
            let glass = UIGlassEffect::effectWithStyle(UIGlassEffectStyle::Regular, mtm);
            glass.setInteractive(true);
            let pill =
                UIVisualEffectView::initWithEffect(UIVisualEffectView::alloc(mtm), Some(&glass));
            pill.setCornerConfiguration(&UICornerConfiguration::capsuleConfiguration());
            pill.setTranslatesAutoresizingMaskIntoConstraints(false);
            pill.setContentCompressionResistancePriority_forAxis(
                UILayoutPriorityRequired,
                UILayoutConstraintAxis::Horizontal,
            );

            let config = UIButtonConfiguration::plainButtonConfiguration(mtm);
            config.setButtonSize(UIButtonConfigurationSize::Small);
            config.setCornerStyle(UIButtonConfigurationCornerStyle::Capsule);
            config.setBaseForegroundColor(Some(&UIColor::labelColor()));
            config.setTitle(Some(&NSString::from_str(&item.label)));
            config.setContentInsets(NSDirectionalEdgeInsets {
                top: 0.0,
                leading: 12.0,
                bottom: 0.0,
                trailing: 12.0,
            });
            if let Some(hint) = item.icon_hint.as_deref() {
                if let Ok(img) = system_image(wand_sf_symbol(Some(hint))) {
                    config.setImage(Some(&img));
                    config.setImagePadding(4.5);
                    config.setPreferredSymbolConfigurationForImage(Some(
                        &UIImageSymbolConfiguration::configurationWithPointSize_weight(
                            QR_SYMBOL_POINT_SIZE,
                            UIImageSymbolWeight::Medium,
                        ),
                    ));
                }
            }

            let win = self.window.clone();
            let item_id = item.id.clone();
            let handler: RcBlock<dyn Fn(NonNull<UIAction>)> =
                RcBlock::new(move |_action: NonNull<UIAction>| emit_qr_item(&win, &item_id));
            let action = unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&handler), mtm) };
            let btn = UIButton::buttonWithConfiguration_primaryAction(&config, Some(&action));
            btn.setTranslatesAutoresizingMaskIntoConstraints(false);
            btn.setContentCompressionResistancePriority_forAxis(
                UILayoutPriorityRequired,
                UILayoutConstraintAxis::Horizontal,
            );
            if let Some(title_label) = btn.titleLabel() {
                title_label.setNumberOfLines(1);
            }
            btn.setAccessibilityLabel(Some(&NSString::from_str(&item.label)), mtm);

            let pill_content = pill.contentView();
            pill_content.addSubview(&btn);
            NSLayoutConstraint::activateConstraints(
                &NSArray::from_retained_slice(&[
                    pill.heightAnchor().constraintEqualToConstant(QR_PILL_HEIGHT),
                    btn.topAnchor()
                        .constraintEqualToAnchor(&pill_content.topAnchor()),
                    btn.bottomAnchor()
                        .constraintEqualToAnchor(&pill_content.bottomAnchor()),
                    btn.leadingAnchor()
                        .constraintEqualToAnchor(&pill_content.leadingAnchor()),
                    btn.trailingAnchor()
                        .constraintEqualToAnchor(&pill_content.trailingAnchor()),
                ]),
                mtm,
            );

            self.qr_stack.addArrangedSubview(&pill);
            self.qr_pills.push(pill);
        }

        self.qr_scroll_view.setHidden(false);
        self.qr_height_constraint.setConstant(QR_ROW_HEIGHT);
        self.qr_gap_constraint.setConstant(QR_ROW_GAP);
        self.qr_scroll_view.setNeedsLayout();
        self.root_view.setNeedsLayout();
    }

    fn update_visibility(&self) {
        let hidden = !self.host_enabled || !self.visible;
        self.root_view.setHidden(hidden);
        if !hidden {
            self.qr_scroll_view.setNeedsLayout();
            self.root_view.setNeedsLayout();
        }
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
            menu_action("附加文件", "paperclip", "attach", false, window, mtm),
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
            menu_action("重新生成", "arrow.clockwise", "regenerate", false, window, mtm),
            menu_action("继续", "arrow.right", "continue", false, window, mtm),
            menu_action("AI 帮答", "person.fill.questionmark", "impersonate", false, window, mtm),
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
            menu_action("开始新聊天", "square.and.pencil", "new_chat", false, window, mtm),
            menu_action("管理聊天文件", "bubble.left.and.bubble.right", "manage_chats", false, window, mtm),
        ]),
        mtm,
    );

    // Bottommost submenu: "扩展 >" directly listing extension items (Apple Notes chevron style).
    let wand_icon = system_image("wand.and.stars").ok();
    let wand_children = build_wand_menu_children(wand_items, wand_pinned, window, mtm);
    let wand_submenu = UIMenu::menuWithTitle_image_identifier_options_children(
        &NSString::from_str("扩展"),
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

fn emit_qr_item(window: &WebviewWindow, item_id: &str) {
    let detail = serde_json::json!({ "action": "qr_item", "itemId": item_id });
    if let Err(error) = window.eval(format!(
        "window.dispatchEvent(new CustomEvent('tt-input-bar-action',{{detail:{detail}}}));"
    )) {
        tracing::warn!("Emit native input bar qr item {item_id}: {error}");
    }
}
