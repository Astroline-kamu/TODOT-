//! macOS：把浮窗放到用户正在用的那块屏上，换桌面、进全屏软件时也都跟着
//! 直接用系统坐标，不经过物理像素换算：几块屏缩放不同时，按窗口原来那块屏的比例换算会落错地方。

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSPopUpMenuWindowLevel, NSScreen, NSWindow, NSWindowCollectionBehavior,
};
use tauri::{ActivationPolicy, AppHandle, WebviewWindow};

/// 取到系统窗口后交给 `act`；不在主线程或取不到时返回 false
pub fn with_window(win: &WebviewWindow, act: impl FnOnce(&NSWindow, MainThreadMarker)) -> bool {
    let Some(main_thread) = MainThreadMarker::new() else {
        return false;
    };
    let Ok(ptr) = win.ns_window() else {
        return false;
    };
    if ptr.is_null() {
        return false;
    }
    // SAFETY: 指针来自仍然存活的 Tauri 窗口，且上面已确认身处主线程
    act(unsafe { &*(ptr as *const NSWindow) }, main_thread);
    true
}

/// 同上，另外交给它键盘焦点所在的屏幕
fn on_active_screen(win: &WebviewWindow, place: impl FnOnce(&NSWindow, &NSScreen)) -> bool {
    let mut placed = false;
    with_window(win, |ns_window, main_thread| {
        if let Some(screen) = NSScreen::mainScreen(main_thread) {
            place(ns_window, &screen);
            placed = true;
        }
    });
    placed
}

/// 每张桌面都有它，别的软件全屏时也浮在上面
fn join_all_spaces(ns_window: &NSWindow) {
    let mut behavior = ns_window.collectionBehavior();
    behavior.remove(NSWindowCollectionBehavior::FullScreenPrimary); // 与 FullScreenAuxiliary 互斥
    behavior.insert(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    ns_window.setCollectionBehavior(behavior);
}

/// macOS 只让“小工具”（不占程序坞的软件）的窗口浮在别的软件的全屏桌面上，而且只看窗口建出来那一刻的身份。
/// 所以建的时候临时换一下，建完马上换回来，程序坞图标照旧
pub fn build_floating<T>(app: &AppHandle, build: impl FnOnce() -> T) -> T {
    let _ = app.set_activation_policy(ActivationPolicy::Accessory);
    let built = build();
    let _ = app.set_activation_policy(ActivationPolicy::Regular);
    built
}

/// 换桌面时跟着走，不留在原来那张上
pub fn follow_spaces(win: &WebviewWindow) -> bool {
    with_window(win, |ns_window, _| join_all_spaces(ns_window))
}

/// 铺满整块屏，并抬到菜单栏和程序坞上面
pub fn cover(win: &WebviewWindow) -> bool {
    on_active_screen(win, |ns_window, screen| {
        ns_window.setLevel(NSPopUpMenuWindowLevel);
        join_all_spaces(ns_window);
        ns_window.setFrame_display(screen.frame(), true);
    })
}

/// 水平居中，上边缘落在屏幕高度的 `top` 处（0 为顶端，1 为底端）
pub fn center_at(win: &WebviewWindow, width: f64, top: f64) -> bool {
    on_active_screen(win, |ns_window, screen| {
        join_all_spaces(ns_window);
        let frame = screen.frame();
        let mut corner = frame.origin; // 系统坐标的 y 轴朝上
        corner.x += ((frame.size.width - width) / 2.0).max(0.0).round();
        corner.y += (frame.size.height * (1.0 - top)).round();
        ns_window.setFrameTopLeftPoint(corner);
    })
}
