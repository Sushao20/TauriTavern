use tauri::WebviewWindow;

/// Applies the iOS WKWebView host policy required by TauriTavern's browser contract.
pub fn configure_main_wkwebview(window: &WebviewWindow) -> tauri::Result<()> {
    let host_window = window.clone();
    window.with_webview(move |webview| unsafe {
        use objc2::runtime::AnyObject;

        let wkwebview_ptr = webview.inner();
        assert!(
            !wkwebview_ptr.is_null(),
            "PlatformWebview.inner() returned a null WKWebView pointer"
        );

        let wkwebview = &*wkwebview_ptr.cast::<AnyObject>();
        super::apple_webview_refresh_rate::enable_native_refresh_rate(wkwebview);
        disable_content_inset_adjustment(wkwebview);
        make_transparent_background(wkwebview);
        disable_text_autosizing(wkwebview);
        crate::platform::ios_window_layout::install(
            &*wkwebview_ptr.cast::<objc2_ui_kit::UIView>(),
            host_window,
        );
        super::apple_webview_js_dialogs::install_js_dialog_ui_delegate(wkwebview);
    })
}

unsafe fn disable_content_inset_adjustment(wkwebview: &objc2::runtime::AnyObject) {
    use objc2::rc::Retained;
    use objc2_ui_kit::{
        UIEdgeInsetsZero, UIScrollView, UIScrollViewContentInsetAdjustmentBehavior,
    };

    let scroll_view: Retained<UIScrollView> = objc2::msg_send![wkwebview, scrollView];
    let zero_insets = unsafe { UIEdgeInsetsZero };
    scroll_view
        .setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
    scroll_view.setContentInset(zero_insets);
    scroll_view.setScrollIndicatorInsets(zero_insets);
    scroll_view.setAutomaticallyAdjustsScrollIndicatorInsets(false);
}

/// Keeps the WKWebView and its scroll surface transparent so rounded keyboard corners never reveal a white strip.
unsafe fn make_transparent_background(wkwebview: &objc2::runtime::AnyObject) {
    use objc2::rc::Retained;
    use objc2::runtime::Bool;
    use objc2::{msg_send, sel};
    use objc2_ui_kit::{UIColor, UIScrollView, UIView};

    let clear = UIColor::clearColor();
    let view = unsafe { &*(wkwebview as *const _ as *const UIView) };
    view.setOpaque(false);
    view.setBackgroundColor(Some(&clear));

    let scroll_view: Retained<UIScrollView> = unsafe { msg_send![wkwebview, scrollView] };
    scroll_view.setOpaque(false);
    scroll_view.setBackgroundColor(Some(&clear));

    let responds: Bool =
        unsafe { msg_send![wkwebview, respondsToSelector: sel!(setUnderPageBackgroundColor:)] };
    if responds.as_bool() {
        let _: () = unsafe { msg_send![wkwebview, setUnderPageBackgroundColor: &*clear] };
    }
}

/// Page text keeps the size its CSS sets, at any view width.
unsafe fn disable_text_autosizing(wkwebview: &objc2::runtime::AnyObject) {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};

    let configuration: Retained<AnyObject> = unsafe { msg_send![wkwebview, configuration] };
    let preferences: Retained<AnyObject> = unsafe { msg_send![&*configuration, preferences] };
    let _: () = unsafe { msg_send![&*preferences, _setTextAutosizingEnabled: Bool::NO] };
}
