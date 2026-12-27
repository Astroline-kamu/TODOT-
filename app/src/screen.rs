//! macOS：把浮窗放到用户正在用的那块屏上
//! 直接用系统坐标，不经过物理像素换算：几块屏缩放不同时，按窗口原来那块屏的比例换算会落错地方。

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSPopUpMenuWindowLevel, NSScreen, NSWindow, NSWindowCollectionBehavior,
};
use tauri::WebviewWindow;

/// 取到窗口和键盘焦点所在的屏幕后交给 `place`；不在主线程或取不到时返回 false
fn on_active_screen(win: &WebviewWindow, place: impl FnOnce(&NSWindow, &NSScreen)) -> bool {
    let Some(screen) = MainThreadMarker::new().and_then(NSScreen::mainScreen) else {
        return false;
    };
    let Ok(ptr) = win.ns_window() else {
        return false;
    };
    if ptr.is_null() {
        return false;
    }
    // SAFETY: 指针来自仍然存活的 Tauri 窗口，且上面已确认身处主线程
    place(unsafe { &*(ptr as *const NSWindow) }, &screen);
    true
}

/// 铺满整块屏，并抬到菜单栏和程序坞上面
pub fn cover(win: &WebviewWindow) -> bool {
    on_active_screen(win, |ns_window, screen| {
        ns_window.setLevel(NSPopUpMenuWindowLevel);
        ns_window.setCollectionBehavior(
            ns_window.collectionBehavior()
                | NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        ns_window.setFrame_display(screen.frame(), true);
    })
}

/// 水平居中，上边缘落在屏幕高度的 `top` 处（0 为顶端，1 为底端）
pub fn center_at(win: &WebviewWindow, width: f64, top: f64) -> bool {
    on_active_screen(win, |ns_window, screen| {
        let frame = screen.frame();
        let mut corner = frame.origin; // 系统坐标的 y 轴朝上
        corner.x += ((frame.size.width - width) / 2.0).max(0.0).round();
        corner.y += (frame.size.height * (1.0 - top)).round();
        ns_window.setFrameTopLeftPoint(corner);
    })
}
