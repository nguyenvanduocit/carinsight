//! Keeps the phone's screen on while the car is connected, as a dashboard should be.
//! iOS ignores the setting while the app is in the background, so only the link decides it.
#![allow(unsafe_code)]

/// Turns the auto-lock off (`true`) or back on. Does nothing off iOS.
pub fn keep_screen_on(on: bool) {
    #[cfg(target_os = "ios")]
    dispatch2::DispatchQueue::main().exec_async(move || {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyClass, AnyObject};
        let Some(class) = AnyClass::get(c"UIApplication") else {
            return;
        };
        // UIKit wants the main thread, which this queue is.
        let app: Option<Retained<AnyObject>> = unsafe { msg_send![class, sharedApplication] };
        if let Some(app) = app {
            let () = unsafe { msg_send![&*app, setIdleTimerDisabled: on] };
        }
    });
    #[cfg(not(target_os = "ios"))]
    let _ = on;
}
