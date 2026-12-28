//! macOS：贴边的 TODOT 收成屏边一小道墨痕。鼠标在哪块屏，墨痕就在哪块屏；碰一下，清单就在这块屏上展开。
//! Windows 上是整扇窗滑出屏幕（见 dock.rs）。这里不能那么做：几块屏挨着时，从中间那条边滑出去就滑到隔壁屏上了。
//! 全程用系统坐标（单位是点，y 轴朝上），不经过物理像素换算。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::dock::{notify_frontend_dock, DockEdge, ManagedDock};
use crate::screen::{build_floating, follow_spaces, with_window};

const MARK_WINDOW_LABEL: &str = "edge-mark";
const MARK_THICK: f64 = 18.0;
const MARK_LONG: f64 = 112.0;
const SNAP: f64 = 24.0;
/// 鼠标停够这么久才算“碰一下”；两块屏之间路过不会误开
const DWELL: Duration = Duration::from_millis(130);
/// 展开、收起时顺着屏边挪的一小段
const SLIDE: f64 = 14.0;

#[derive(Default)]
struct EdgeInner {
    /// 停在屏边的哪一截：0 为左 / 上端，1 为右 / 下端
    along: Option<f64>,
    /// 墨痕此刻的位置
    mark: Option<NSRect>,
    touched_since: Option<Instant>,
    /// 不是用鼠标碰开的（菜单栏、提醒里点开），等鼠标进来过一回再谈收起
    await_entry: bool,
}

#[derive(Default)]
pub struct ManagedEdge {
    inner: Mutex<EdgeInner>,
    mark_shown: Arc<AtomicBool>,
}

fn contains(r: &NSRect, p: NSPoint, pad: f64) -> bool {
    p.x >= r.origin.x - pad
        && p.x <= r.origin.x + r.size.width + pad
        && p.y >= r.origin.y - pad
        && p.y <= r.origin.y + r.size.height + pad
}

/// 长 `len` 的东西在 [lo, lo + span] 里，中点落在比例 `along` 处，不越界
fn along_origin(lo: f64, span: f64, len: f64, along: f64) -> f64 {
    let room = (span - len).max(0.0);
    lo + (span * along - len / 2.0).clamp(0.0, room)
}

/// 贴着 `area` 的某条边放一个 `size` 大的矩形
fn rect_at_edge(edge: DockEdge, area: &NSRect, size: NSSize, along: f64) -> NSRect {
    let (left, bottom) = (area.origin.x, area.origin.y);
    let (w, h) = (area.size.width, area.size.height);
    // 竖边的比例从上往下量，系统坐标是从下往上
    let y = along_origin(bottom, h, size.height, 1.0 - along);
    let x = along_origin(left, w, size.width, along);
    let origin = match edge {
        DockEdge::Left => NSPoint::new(left, y),
        DockEdge::Right => NSPoint::new(left + w - size.width, y),
        _ => NSPoint::new(x, bottom + h - size.height),
    };
    NSRect::new(origin, size)
}

fn along_of(edge: DockEdge, area: &NSRect, frame: &NSRect) -> f64 {
    let v = match edge {
        DockEdge::Top => (frame.origin.x + frame.size.width / 2.0 - area.origin.x) / area.size.width,
        _ => 1.0 - (frame.origin.y + frame.size.height / 2.0 - area.origin.y) / area.size.height,
    };
    v.clamp(0.0, 1.0)
}

/// 展开时从屏边冒出来，收起时缩回去：离屏边还差的那一小段
fn slide_from(edge: DockEdge, at: NSPoint, share: f64) -> NSPoint {
    let d = SLIDE * share;
    match edge {
        DockEdge::Left => NSPoint::new(at.x - d, at.y),
        DockEdge::Right => NSPoint::new(at.x + d, at.y),
        _ => NSPoint::new(at.x, at.y + d),
    }
}

/// 鼠标所在的屏幕信息：完整屏框（判断邻屏接缝）与可用区域（去掉菜单栏和程序坞）
#[derive(Clone, Copy)]
struct ScreenArea {
    frame: NSRect,
    visible: NSRect,
}

fn all_screen_areas(main_thread: MainThreadMarker) -> Vec<ScreenArea> {
    NSScreen::screens(main_thread)
        .iter()
        .map(|s| ScreenArea {
            frame: s.frame(),
            visible: s.visibleFrame(),
        })
        .collect()
}

fn screen_under(mouse: NSPoint, all: &[ScreenArea], main_thread: MainThreadMarker) -> Option<ScreenArea> {
    all.iter()
        .copied()
        .find(|s| contains(&s.frame, mouse, 0.5))
        .or_else(|| {
            NSScreen::mainScreen(main_thread).map(|s| ScreenArea {
                frame: s.frame(),
                visible: s.visibleFrame(),
            })
        })
}

fn rects_equal(a: &NSRect, b: &NSRect) -> bool {
    (a.origin.x - b.origin.x).abs() < 1.0
        && (a.origin.y - b.origin.y).abs() < 1.0
        && (a.size.width - b.size.width).abs() < 1.0
        && (a.size.height - b.size.height).abs() < 1.0
}

fn spans_overlap_f64(a0: f64, a1: f64, b0: f64, b1: f64) -> bool {
    a0.max(b0) + 16.0 < a1.min(b1)
}

/// 判断某块屏的这一侧是否贴着另一块屏（共享内接缝）
fn is_inner_seam(edge: DockEdge, target: &ScreenArea, all: &[ScreenArea]) -> bool {
    if edge == DockEdge::None || all.len() <= 1 {
        return false;
    }
    let a = target.frame;
    let a_right = a.origin.x + a.size.width;
    let a_top = a.origin.y + a.size.height;
    all.iter().any(|other| {
        let b = other.frame;
        if rects_equal(&a, &b) {
            return false;
        }
        let b_right = b.origin.x + b.size.width;
        let b_top = b.origin.y + b.size.height;
        match edge {
            DockEdge::Left => {
                (b_right - a.origin.x).abs() <= 16.0
                    && spans_overlap_f64(a.origin.y, a_top, b.origin.y, b_top)
            }
            DockEdge::Right => {
                (b.origin.x - a_right).abs() <= 16.0
                    && spans_overlap_f64(a.origin.y, a_top, b.origin.y, b_top)
            }
            DockEdge::Top => {
                (b.origin.y - a_top).abs() <= 16.0
                    && spans_overlap_f64(a.origin.x, a_right, b.origin.x, b_right)
            }
            DockEdge::None => false,
        }
    })
}

fn resolve_outer_area(
    edge: DockEdge,
    preferred: ScreenArea,
    all: &[ScreenArea],
    mouse: NSPoint,
) -> ScreenArea {
    if !is_inner_seam(edge, &preferred, all) {
        return preferred;
    }
    all.iter()
        .copied()
        .filter(|s| !is_inner_seam(edge, s, all))
        .min_by(|a, b| {
            let ca = rect_center(&a.visible);
            let cb = rect_center(&b.visible);
            let da = (ca.x - mouse.x).powi(2) + (ca.y - mouse.y).powi(2);
            let db = (cb.x - mouse.x).powi(2) + (cb.y - mouse.y).powi(2);
            da.total_cmp(&db)
        })
        .unwrap_or(preferred)
}

fn area_for_edge(edge: DockEdge, mouse: NSPoint, main_thread: MainThreadMarker) -> Option<NSRect> {
    let all = all_screen_areas(main_thread);
    let cur = screen_under(mouse, &all, main_thread)?;
    Some(resolve_outer_area(edge, cur, &all, mouse).visible)
}

fn mark_window(app: &tauri::AppHandle, edge: DockEdge) -> Option<WebviewWindow> {
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        return Some(win);
    }
    let win = build_floating(app, || {
        WebviewWindowBuilder::new(app, MARK_WINDOW_LABEL, WebviewUrl::App("mark.html".into()))
            .title("TODOT 屏边墨痕")
            // 头一回亮相时页面还没载完，叫不到它，贴哪条边先写在这儿
            .initialization_script(format!("window.__todotEdge = '{}';", edge.as_str()))
            .inner_size(MARK_THICK, MARK_LONG)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focusable(false)
            .visible(false)
            .build()
    })
    .ok()?;
    follow_spaces(&win);
    // 只看鼠标在不在上面，不挡底下软件的滚动条
    with_window(&win, |ns_window, _| ns_window.setIgnoresMouseEvents(true));
    Some(win)
}

fn show_mark(app: &tauri::AppHandle, edge: DockEdge, area: &NSRect, along: f64) {
    let size = match edge {
        DockEdge::Top => NSSize::new(MARK_LONG, MARK_THICK),
        _ => NSSize::new(MARK_THICK, MARK_LONG),
    };
    let rect = rect_at_edge(edge, area, size, along);
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if let Ok(mut g) = state.inner.lock() {
        g.mark = Some(rect);
        g.touched_since = None;
    }
    let Some(win) = mark_window(app, edge) else {
        return;
    };
    with_window(&win, |ns_window, _| {
        ns_window.setFrame_display(rect, true);
        ns_window.orderFrontRegardless();
    });
    state.mark_shown.store(true, Ordering::SeqCst);
    refresh_mark(app, Some(edge));
}

fn hide_mark(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if state.mark_shown.swap(false, Ordering::SeqCst) {
        if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
            with_window(&win, |ns_window, _| ns_window.orderOut(None));
        }
    }
    if let Ok(mut g) = state.inner.lock() {
        g.mark = None;
        g.touched_since = None;
    };
}

/// 清单有变动时，让墨痕上的数跟着变
pub fn refresh_mark(app: &tauri::AppHandle, edge: Option<DockEdge>) {
    let shown = app
        .try_state::<ManagedEdge>()
        .map(|s| s.mark_shown.load(Ordering::SeqCst))
        .unwrap_or(false);
    if !shown {
        return;
    }
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        let edge = edge.map(|e| format!("'{}'", e.as_str())).unwrap_or_default();
        let _ = win.eval(&format!("window.__todotMark && window.__todotMark({edge});"));
    }
}

/// 一格一格挪位置、改浓淡；中途又被叫去做别的就让位
fn glide(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    edge: DockEdge,
    home: NSPoint,
    opening: bool,
    after: impl FnOnce(&tauri::AppHandle, &NSWindow) + Send + 'static,
) {
    let Some(dock) = app.try_state::<ManagedDock>() else {
        return;
    };
    let my_gen = dock.anim_gen.fetch_add(1, Ordering::SeqCst) + 1;
    dock.animating.store(true, Ordering::SeqCst);
    let (gen, animating) = (Arc::clone(&dock.anim_gen), Arc::clone(&dock.animating));
    let (app, win) = (app.clone(), win.clone());
    let (home_x, home_y) = (home.x, home.y);
    thread::spawn(move || {
        const STEPS: u32 = 10;
        for step in 1..=STEPS {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            let t = f64::from(step) / f64::from(STEPS);
            let eased = 1.0 - (1.0 - t).powi(3);
            let open = if opening { eased } else { 1.0 - eased };
            let (w, gen) = (win.clone(), Arc::clone(&gen));
            let _ = win.run_on_main_thread(move || {
                if gen.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                with_window(&w, |ns_window, _| {
                    ns_window.setAlphaValue(open);
                    ns_window.setFrameOrigin(slide_from(edge, NSPoint::new(home_x, home_y), 1.0 - open));
                });
            });
            thread::sleep(Duration::from_millis(14));
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            with_window(&win, |ns_window, _| after(&handle, ns_window));
            if let Some(dock) = handle.try_state::<ManagedDock>() {
                dock.touch_programmatic();
            }
            animating.store(false, Ordering::SeqCst);
        });
    });
}

/// 在墨痕所在的那块屏上展开清单
pub fn open(app: &tauri::AppHandle, by_mouse: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let (Some(win), Some(dock), Some(state)) = (
            handle.get_webview_window("main"),
            handle.try_state::<ManagedDock>(),
            handle.try_state::<ManagedEdge>(),
        ) else {
            return;
        };
        let edge = match dock.inner.lock() {
            Ok(mut g) if g.retracted && g.edge != DockEdge::None => {
                g.retracted = false;
                g.outside_since = None;
                g.last_programmatic_move = Instant::now();
                g.edge
            }
            _ => return,
        };
        let along = match state.inner.lock() {
            Ok(mut g) => {
                g.await_entry = !by_mouse;
                g.along.unwrap_or(0.5)
            }
            Err(_) => 0.5,
        };
        hide_mark(&handle);
        with_window(&win, |ns_window, main_thread| {
            let Some(area) = area_for_edge(edge, NSEvent::mouseLocation(), main_thread) else {
                return;
            };
            let home = rect_at_edge(edge, &area, ns_window.frame().size, along).origin;
            if !ns_window.isVisible() {
                ns_window.setAlphaValue(0.0);
                ns_window.setFrameOrigin(slide_from(edge, home, 1.0));
            }
            ns_window.orderFrontRegardless();
            notify_frontend_dock(&win, edge, false);
            glide(&handle, &win, edge, home, true, move |_, ns_window| {
                ns_window.setAlphaValue(1.0);
                ns_window.setFrameOrigin(home);
            });
        });
    });
}

/// 用快捷键唤出来的：等鼠标进来过一回再谈收起
pub fn hold_open(app: &tauri::AppHandle) {
    if let Some(dock) = app.try_state::<ManagedDock>() {
        dock.hold_open();
    }
    if let Some(state) = app.try_state::<ManagedEdge>() {
        if let Ok(mut g) = state.inner.lock() {
            g.await_entry = true;
        }
    }
}

/// 贴着边、展开着的，收回屏边；没贴边就什么也不做，返回 false
pub fn tuck(app: &tauri::AppHandle) -> bool {
    let (Some(win), Some(dock)) = (
        app.get_webview_window("main"),
        app.try_state::<ManagedDock>(),
    ) else {
        return false;
    };
    if dock.is_maximized() {
        return false;
    }
    let edge = match dock.inner.lock() {
        Ok(g) if g.enabled && !g.retracted && g.edge != DockEdge::None => g.edge,
        _ => return false,
    };
    with_window(&win, |ns_window, _| close(app, &win, edge, ns_window))
}

/// 清单缩回屏边，换成墨痕
fn close(app: &tauri::AppHandle, win: &WebviewWindow, edge: DockEdge, ns_window: &NSWindow) {
    if let Some(dock) = app.try_state::<ManagedDock>() {
        if let Ok(mut g) = dock.inner.lock() {
            g.retracted = true;
            g.outside_since = None;
        }
    }
    let home = ns_window.frame().origin;
    glide(app, win, edge, home, false, move |app, ns_window| {
        ns_window.orderOut(None);
        ns_window.setAlphaValue(1.0);
        ns_window.setFrameOrigin(home);
        place_mark(app, edge);
    });
}

fn place_mark(app: &tauri::AppHandle, edge: DockEdge) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let along = app
        .try_state::<ManagedEdge>()
        .and_then(|s| s.inner.lock().ok().and_then(|g| g.along))
        .unwrap_or(0.5);
    if let Some(area) = area_for_edge(edge, NSEvent::mouseLocation(), main_thread) {
        show_mark(app, edge, &area, along);
    }
}

fn tick(app: &tauri::AppHandle, persist: &dyn Fn(DockEdge, i32, i32)) {
    let (Some(win), Some(dock), Some(state)) = (
        app.get_webview_window("main"),
        app.try_state::<ManagedDock>(),
        app.try_state::<ManagedEdge>(),
    ) else {
        return;
    };
    if dock.animating.load(Ordering::SeqCst) || NSEvent::pressedMouseButtons() & 1 != 0 {
        return;
    }
    if dock.is_maximized() {
        hide_mark(app);
        return;
    }
    let Ok((enabled, edge, retracted, pending_snap, last_move, editing, grace)) =
        dock.inner.lock().map(|g| {
            (
                g.enabled,
                g.edge,
                g.retracted,
                g.pending_snap_check,
                g.last_user_move,
                g.editing_input,
                g.grace_until,
            )
        })
    else {
        return;
    };
    let mouse = NSEvent::mouseLocation();

    with_window(&win, |ns_window, main_thread| {
        // 收着：墨痕只在真实外边缘跟随换屏，不落两屏中缝；停够了就展开
        if enabled && retracted && edge != DockEdge::None {
            let Some(area) = area_for_edge(edge, mouse, main_thread) else {
                return;
            };
            let mark = state.inner.lock().ok().and_then(|g| g.mark);
            match mark {
                Some(rect) if contains(&area, rect_center(&rect), 0.0) => {
                    let ready = state.inner.lock().map(|mut g| {
                        if !contains(&rect, mouse, 1.0) {
                            g.touched_since = None;
                            return false;
                        }
                        g.touched_since.get_or_insert_with(Instant::now).elapsed() >= DWELL
                    });
                    if ready.unwrap_or(false) {
                        open(app, true);
                    }
                }
                _ => place_mark(app, edge),
            }
            return;
        }

        hide_mark(app);
        if !enabled || !ns_window.isVisible() {
            return;
        }
        if ns_window.alphaValue() < 1.0 {
            ns_window.setAlphaValue(1.0); // 动画半路被打断，别留个半透明的
        }
        let Some(cur_screen) = ns_window.screen().map(|s| ScreenArea {
            frame: s.frame(),
            visible: s.visibleFrame(),
        }) else {
            return;
        };
        let all_screens = all_screen_areas(main_thread);
        let area = cur_screen.visible;
        let frame = ns_window.frame();

        // 拖完松手：只吸附到多屏外轮廓上的左 / 右 / 上边，跳过两屏共享中缝
        if pending_snap && last_move.elapsed() >= Duration::from_millis(160) {
            let (right, top) = (area.origin.x + area.size.width, area.origin.y + area.size.height);
            let candidates = [
                (DockEdge::Left, frame.origin.x <= area.origin.x + SNAP),
                (DockEdge::Right, frame.origin.x + frame.size.width >= right - SNAP),
                (DockEdge::Top, frame.origin.y + frame.size.height >= top - SNAP),
            ];
            let found = candidates
                .into_iter()
                .find(|(e, near)| *near && !is_inner_seam(*e, &cur_screen, &all_screens))
                .map(|(e, _)| e)
                .unwrap_or(DockEdge::None);
            if let Ok(mut g) = dock.inner.lock() {
                g.pending_snap_check = false;
                g.edge = found;
                g.outside_since = None;
                g.last_programmatic_move = Instant::now();
            }
            if let Ok(mut g) = state.inner.lock() {
                g.along = (found != DockEdge::None).then(|| along_of(found, &area, &frame));
            }
            if let (true, Ok(g)) = (found != DockEdge::None, state.inner.lock()) {
                let along = g.along.unwrap_or(0.5);
                drop(g);
                ns_window.setFrameOrigin(rect_at_edge(found, &area, frame.size, along).origin);
            }
            notify_frontend_dock(&win, found, false);
            if let Ok(pos) = win.outer_position() {
                persist(found, pos.x, pos.y);
            }
            return;
        }
        if edge == DockEdge::None {
            return;
        }
        if is_inner_seam(edge, &cur_screen, &all_screens) {
            if let Ok(mut g) = dock.inner.lock() {
                g.edge = DockEdge::None;
                g.retracted = false;
                g.outside_since = None;
            }
            if let Ok(mut g) = state.inner.lock() {
                g.along = None;
            }
            notify_frontend_dock(&win, DockEdge::None, false);
            if let Ok(pos) = win.outer_position() {
                persist(DockEdge::None, pos.x, pos.y);
            }
            return;
        }

        // 展开着：鼠标挪开一会儿就收；正在打字、开着系统对话框时不收
        let inside = contains(&frame, mouse, 6.0);
        let is_key = ns_window.isKeyWindow();
        let awaiting = state
            .inner
            .lock()
            .map(|mut g| {
                g.along.get_or_insert_with(|| along_of(edge, &area, &frame));
                if Instant::now() >= grace {
                    g.await_entry &= is_key;
                }
                g.await_entry &= !inside;
                g.await_entry
            })
            .unwrap_or(false);
        let busy = ns_window.attachedSheet().is_some() || (is_key && editing);
        let leave = dock
            .inner
            .lock()
            .map(|mut g| {
                if inside || busy || awaiting || Instant::now() < grace {
                    g.outside_since = None;
                    return false;
                }
                let delay = Duration::from_millis(if is_key { 620 } else { 360 });
                g.outside_since.get_or_insert_with(Instant::now).elapsed() >= delay
            })
            .unwrap_or(false);
        if leave {
            close(app, &win, edge, ns_window);
        }
    });
}

fn rect_center(r: &NSRect) -> NSPoint {
    NSPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0)
}

pub fn spawn_watcher<F>(app: tauri::AppHandle, persist: F)
where
    F: Fn(DockEdge, i32, i32) + Send + Sync + 'static,
{
    let persist = Arc::new(persist);
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(80));
        // 没贴边、也没什么要收拾的，就不去打扰主线程
        let idle = match (app.try_state::<ManagedDock>(), app.try_state::<ManagedEdge>()) {
            (Some(dock), Some(state)) => {
                !state.mark_shown.load(Ordering::SeqCst)
                    && dock
                        .inner
                        .lock()
                        .map(|g| g.edge == DockEdge::None && !g.pending_snap_check)
                        .unwrap_or(true)
            }
            _ => true,
        };
        if idle {
            continue;
        }
        let (handle, persist) = (app.clone(), Arc::clone(&persist));
        let _ = app.run_on_main_thread(move || tick(&handle, persist.as_ref()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> NSRect {
        // 右边那块屏：左边缘不在 0，底下留着程序坞
        NSRect::new(NSPoint::new(1920.0, 76.0), NSSize::new(1920.0, 974.0))
    }

    #[test]
    fn panel_hugs_its_edge_and_stays_on_the_same_screen() {
        let size = NSSize::new(340.0, 580.0);
        let left = rect_at_edge(DockEdge::Left, &area(), size, 0.5);
        assert_eq!(left.origin.x, 1920.0);
        let right = rect_at_edge(DockEdge::Right, &area(), size, 0.5);
        assert_eq!(right.origin.x + 340.0, 3840.0);
        let top = rect_at_edge(DockEdge::Top, &area(), size, 0.5);
        assert_eq!(top.origin.y + 580.0, 1050.0);
        for along in [0.0, 0.02, 1.0] {
            let r = rect_at_edge(DockEdge::Right, &area(), size, along);
            assert!(r.origin.y >= 76.0 && r.origin.y + 580.0 <= 1050.0);
        }
    }

    #[test]
    fn position_along_the_edge_survives_a_round_trip() {
        let size = NSSize::new(340.0, 580.0);
        for edge in [DockEdge::Left, DockEdge::Right, DockEdge::Top] {
            let r = rect_at_edge(edge, &area(), size, 0.6);
            assert!((along_of(edge, &area(), &r) - 0.6).abs() < 1e-9);
        }
    }

    #[test]
    fn shared_seam_between_monitors_is_not_an_outer_edge() {
        let left = ScreenArea {
            frame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1920.0, 1080.0)),
            visible: NSRect::new(NSPoint::new(0.0, 76.0), NSSize::new(1920.0, 974.0)),
        };
        let right = ScreenArea {
            frame: NSRect::new(NSPoint::new(1920.0, 0.0), NSSize::new(1920.0, 1080.0)),
            visible: NSRect::new(NSPoint::new(1920.0, 76.0), NSSize::new(1920.0, 974.0)),
        };
        let all = [left, right];
        assert!(is_inner_seam(DockEdge::Right, &left, &all));
        assert!(is_inner_seam(DockEdge::Left, &right, &all));
        assert!(!is_inner_seam(DockEdge::Left, &left, &all));
        assert!(!is_inner_seam(DockEdge::Right, &right, &all));
        let chosen = resolve_outer_area(DockEdge::Left, right, &all, NSPoint::new(2600.0, 500.0));
        assert!(rects_equal(&chosen.frame, &left.frame));
    }
}
