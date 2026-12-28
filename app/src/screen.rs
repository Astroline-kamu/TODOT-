//! macOS：把浮窗放到用户正在用的那块屏上，换桌面、进全屏软件时也都跟着
//! 直接用系统坐标，不经过物理像素换算：几块屏缩放不同时，按窗口原来那块屏的比例换算会落错地方。

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSPopUpMenuWindowLevel, NSScreen, NSWindow, NSWindowCollectionBehavior,
};
use objc2_foundation::{NSPoint, NSRect};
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

/// 主屏的高：系统的 y 轴从主屏底边朝上，存的是从顶边朝下
fn primary_height(main_thread: MainThreadMarker) -> Option<f64> {
    NSScreen::screens(main_thread)
        .iter()
        .next()
        .map(|s| s.frame().size.height)
}

/// 窗口左上角在哪，单位是点。物理像素的坐标换一块缩放不同的屏就对不上了，不能拿来存
pub fn top_left(win: &WebviewWindow) -> Option<(i32, i32)> {
    let mut at = None;
    with_window(win, |ns_window, main_thread| {
        let f = ns_window.frame();
        at = primary_height(main_thread).map(|h| {
            let y = h - f.origin.y - f.size.height;
            (f.origin.x.round() as i32, y.round() as i32)
        });
    });
    at
}

/// 把窗口左上角放回存下的地方；标题栏落不到任何一块屏上就不动它。
/// `points` 为假是早先的版本记的物理像素，按所在那块屏的缩放换算回来
pub fn put_top_left(win: &WebviewWindow, x: f64, y: f64, points: bool) {
    with_window(win, |ns_window, main_thread| {
        let Some(h) = primary_height(main_thread) else {
            return;
        };
        let width = ns_window.frame().size.width;
        for screen in NSScreen::screens(main_thread).iter() {
            let scale = if points { 1.0 } else { screen.backingScaleFactor() };
            if let Some(corner) = corner_on(&screen.frame(), h, width, x / scale, y / scale) {
                ns_window.setFrameTopLeftPoint(corner);
                return;
            }
        }
    });
}

/// 左上角在 (x, y)（从顶边往下量）的窗口，标题栏露在 `frame` 这块屏上时，换成系统坐标
fn corner_on(frame: &NSRect, primary_height: f64, width: f64, x: f64, y: f64) -> Option<NSPoint> {
    let top = primary_height - y;
    title_on(frame, x, top, width).then(|| NSPoint::new(x, top))
}

/// 上边缘在 `top`（系统坐标）的窗口，标题栏在 `frame` 这块屏上够不够得着
fn title_on(frame: &NSRect, x: f64, top: f64, width: f64) -> bool {
    let (left, bottom) = (frame.origin.x, frame.origin.y);
    (x + width - 80.0 >= left && x + 80.0 <= left + frame.size.width)
        && (top - 40.0 >= bottom && top <= bottom + frame.size.height + 40.0)
}

pub fn frame(win: &WebviewWindow) -> Option<NSRect> {
    let mut frame = None;
    with_window(win, |ns_window, _| frame = Some(ns_window.frame()));
    frame
}

/// 铺满窗口所在的那块屏，让开菜单栏和程序坞
pub fn fill(win: &WebviewWindow) {
    with_window(win, |ns_window, main_thread| {
        let screen = ns_window.screen().or_else(|| NSScreen::mainScreen(main_thread));
        if let Some(screen) = screen {
            ns_window.setFrame_display_animate(screen.visibleFrame(), true, true);
        }
    });
}

/// 窗口所在屏的可用高度（逻辑点），供全屏态收起再展开时回到铺满高度
pub fn visible_height(win: &WebviewWindow) -> Option<f64> {
    let mut height = None;
    with_window(win, |ns_window, main_thread| {
        let screen = ns_window.screen().or_else(|| NSScreen::mainScreen(main_thread));
        height = screen.map(|s| s.visibleFrame().size.height);
    });
    height
}

/// 全屏状态下拖动标题栏：把窗口立刻还原到 `width × height` 并对齐到当前鼠标指针下方，无缝接续拖动
pub fn restore_under_cursor(
    win: &WebviewWindow,
    width: f64,
    height: f64,
    grab_ratio: f64,
    grab_offset_y: f64,
) {
    use objc2_app_kit::NSEvent;
    use objc2_foundation::NSSize;
    with_window(win, |ns_window, _| {
        let mouse = NSEvent::mouseLocation();
        let x = (mouse.x - width * grab_ratio.clamp(0.08, 0.92)).round();
        // macOS y 轴朝上：顶边 = mouse.y + grab_offset_y，底边 = 顶边 - height
        let y = (mouse.y + grab_offset_y.clamp(8.0, 48.0) - height).round();
        let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        ns_window.setFrame_display(frame, true);
    });
}

/// 把窗口放回 `frame`；标题栏落不到任何一块屏上时返回 false
pub fn put_frame(win: &WebviewWindow, frame: NSRect) -> bool {
    let mut seen = false;
    with_window(win, |ns_window, main_thread| {
        ns_window.setFrame_display_animate(frame, true, true);
        let top = frame.origin.y + frame.size.height;
        seen = NSScreen::screens(main_thread)
            .iter()
            .any(|s| title_on(&s.frame(), frame.origin.x, top, frame.size.width));
    });
    seen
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

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSSize;

    #[test]
    fn saved_position_comes_back_on_the_same_screen() {
        // 左边一倍屏是主屏，右边两倍屏
        let left = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1920.0, 1080.0));
        let right = NSRect::new(NSPoint::new(1920.0, 0.0), NSSize::new(1920.0, 1080.0));
        let on = |f, x, y| corner_on(f, 1080.0, 340.0, x, y).map(|p| (p.x, p.y));
        assert_eq!(on(&right, 1938.0, 500.0), Some((1938.0, 580.0)));
        assert_eq!(on(&left, 1938.0, 500.0), None);
        // 早先记的物理像素：只有按右边那块的两倍缩放换算才对得上
        assert_eq!(on(&left, 3876.0, 1000.0), None);
        assert_eq!(on(&right, 3876.0 / 2.0, 1000.0 / 2.0), Some((1938.0, 580.0)));
        // 屏幕拔掉了，哪儿都不算
        assert_eq!(on(&left, 3000.0, 200.0), None);
    }
}
