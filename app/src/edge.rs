//! macOS：贴边的 TODOT 收成屏边一小道墨痕。鼠标在哪块屏，墨痕就在哪块屏；碰一下，清单就在这块屏上紧贴屏边展开。
//! 鼠标停在抓手上时，抓手浮在展开的清单之上并行显示、随时可拖；鼠标移入清单后抓手自动隐藏；都移开后收起清单只留抓手。
//! 两块屏中间那条接缝不算边，吸附、跟随、拖动都跳过它。Windows 的写法在 edge_win.rs，规矩一样。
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
use crate::hotkey;
use crate::screen::{build_floating, follow_spaces, top_left, with_window};

const MARK_WINDOW_LABEL: &str = "edge-mark";
const MARK_THICK: f64 = 14.0;
const MARK_LONG: f64 = 84.0;
const SNAP: f64 = 24.0;
/// 按住后挪出这么远才算拖
const DRAG_START: f64 = 4.0;
/// 拖到屏角附近时，偏向原来那条边一点，免得来回跳
const EDGE_STICK: f64 = 24.0;
/// 鼠标在墨痕这么近的地方动着时看得勤一些，按下去才接得住
const NEAR: f64 = 60.0;
/// 鼠标停够这么久才算“碰一下”；两块屏之间路过不会误开，展开后抓手仍保留在鼠标下随时可拖
const DWELL: Duration = Duration::from_millis(160);
/// 展开、收起时顺着屏边滑动的距离（配合透明度渐显/渐隐，顺滑弹出收起）
const SLIDE: f64 = 44.0;

/// 鼠标按在墨痕上了
#[derive(Clone, Copy)]
struct Grip {
    from: NSPoint,
    /// 按的地方离墨痕那一头（上端 / 左端）多远
    offset: f64,
    moving: bool,
}

#[derive(Default)]
struct EdgeInner {
    /// 停在屏边的哪一截：0 为左 / 上端，1 为右 / 下端
    along: Option<f64>,
    /// 启动后头一回把清单摆到墨痕旁边了没有
    placed: bool,
    /// 墨痕此刻的位置
    mark: Option<NSRect>,
    touched_since: Option<Instant>,
    /// 不是用鼠标碰开的（菜单栏、提醒里点开），等鼠标进来过一回再谈收起
    await_entry: bool,
    grip: Option<Grip>,
    /// 上一回看时左键是不是按着；只有在墨痕上按下的才算拖它
    was_down: bool,
    last_at: Option<NSPoint>,
    /// 上一回看时鼠标在墨痕上的位置
    last_over: Option<NSPoint>,
    /// 刚拖完，鼠标还压在上面，先挪开一回再谈展开
    just_dropped: bool,
    /// 墨痕这会儿收不收点击
    catching: bool,
    /// 按下墨痕之前在用的软件，拖完把键盘还给它
    front_app: isize,
}

#[derive(Default)]
pub struct ManagedEdge {
    inner: Mutex<EdgeInner>,
    mark_shown: Arc<AtomicBool>,
    near: AtomicBool,
}

impl ManagedEdge {
    /// 上次停在哪一截，这次还在哪儿
    pub fn at(along: Option<f64>) -> Self {
        let state = Self::default();
        if let Ok(mut g) = state.inner.lock() {
            g.along = along;
        }
        state
    }
}

/// 记下贴的边、停在哪一截、清单的位置
type Persist = dyn Fn(DockEdge, Option<f64>, i32, i32);

/// 鼠标在哪、左键按着没有
fn pointer() -> (NSPoint, bool) {
    (NSEvent::mouseLocation(), NSEvent::pressedMouseButtons() & 1 != 0)
}

/// 记录左键状态并返回本次是否为“刚按下”沿（绝不能对 `replace` 短路，否则松手后 `was_down` 会永久卡在 `true`）
fn track_press(was_down: &mut bool, down: bool) -> bool {
    let prev = std::mem::replace(was_down, down);
    down && !prev
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExpandedMarkAction {
    Show,
    Hide,
    Keep,
}

fn expanded_mark_action(
    on_mark: bool,
    in_panel: bool,
    busy: bool,
    awaiting: bool,
) -> ExpandedMarkAction {
    if on_mark {
        ExpandedMarkAction::Show
    } else if in_panel || busy || awaiting {
        ExpandedMarkAction::Hide
    } else {
        ExpandedMarkAction::Keep
    }
}

fn contains(r: &NSRect, p: NSPoint, pad: f64) -> bool {
    p.x >= r.origin.x - pad
        && p.x <= r.origin.x + r.size.width + pad
        && p.y >= r.origin.y - pad
        && p.y <= r.origin.y + r.size.height + pad
}

/// 长 `len` 的东西放在 [lo, lo + span] 里：`along` 为 0 顶着这一头，为 1 顶着那一头。
/// 墨痕和清单用同一个比例，所以两样都到得了头，墨痕也总落在清单旁边
fn along_origin(lo: f64, span: f64, len: f64, along: f64) -> f64 {
    lo + (span - len).max(0.0) * along
}

/// 反过来：起点在 `at` 时是多少比例
fn along_share(lo: f64, span: f64, len: f64, at: f64) -> f64 {
    let room = span - len;
    if room <= 0.0 {
        return 0.5;
    }
    ((at - lo) / room).clamp(0.0, 1.0)
}

fn mark_size(edge: DockEdge) -> NSSize {
    match edge {
        DockEdge::Top => NSSize::new(MARK_LONG, MARK_THICK),
        _ => NSSize::new(MARK_THICK, MARK_LONG),
    }
}

/// 清单展开时紧贴屏边的位置
fn panel_home(edge: DockEdge, area: &NSRect, size: NSSize, along: f64) -> NSPoint {
    rect_at_edge(edge, area, size, along, 0.0).origin
}

/// 离 `area` 的某条边 `inset` 远，放一个 `size` 大的矩形
fn rect_at_edge(edge: DockEdge, area: &NSRect, size: NSSize, along: f64, inset: f64) -> NSRect {
    let (left, bottom) = (area.origin.x, area.origin.y);
    let (w, h) = (area.size.width, area.size.height);
    // 竖边的比例从上往下量，系统坐标是从下往上
    let y = along_origin(bottom, h, size.height, 1.0 - along).round();
    let x = along_origin(left, w, size.width, along).round();
    let origin = match edge {
        DockEdge::Left => NSPoint::new(left + inset, y),
        DockEdge::Right => NSPoint::new(left + w - size.width - inset, y),
        _ => NSPoint::new(x, bottom + h - size.height - inset),
    };
    NSRect::new(origin, size)
}

fn along_of(edge: DockEdge, area: &NSRect, frame: &NSRect) -> f64 {
    let (at, len) = (frame.origin, frame.size);
    match edge {
        DockEdge::Top => along_share(area.origin.x, area.size.width, len.width, at.x),
        _ => 1.0 - along_share(area.origin.y, area.size.height, len.height, at.y),
    }
}

/// 墨痕被拖到 `p` 时该贴哪条边、停在哪一截：离哪条边近就贴哪条，两屏中间的接缝不算。
/// 这块屏三面都挨着别的屏就没处贴，返回 None
fn dragged_to(
    p: NSPoint,
    screen: &ScreenArea,
    all: &[ScreenArea],
    now: DockEdge,
    offset: f64,
) -> Option<(DockEdge, f64)> {
    let area = &screen.visible;
    let (right, top) = (area.origin.x + area.size.width, area.origin.y + area.size.height);
    let far = |edge, d: f64| (edge, if edge == now { d - EDGE_STICK } else { d });
    let sides = [
        far(DockEdge::Left, p.x - area.origin.x),
        far(DockEdge::Right, right - p.x),
        far(DockEdge::Top, top - p.y),
    ];
    let edge = sides
        .into_iter()
        .filter(|(edge, _)| !is_inner_seam(*edge, screen, all))
        .min_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    let along = match edge {
        DockEdge::Top => along_share(area.origin.x, area.size.width, MARK_LONG, p.x - offset),
        _ => along_share(0.0, area.size.height, MARK_LONG, top - p.y - offset),
    };
    Some((edge, along))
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
    // 平时不收点击，不挡底下软件的滚动条；鼠标停到它上面才收，好拖（见 catch_clicks）
    with_window(&win, |ns_window, _| ns_window.setIgnoresMouseEvents(true));
    Some(win)
}

/// 把墨痕摆到该在的地方；已经在那儿就不动它
fn show_mark(app: &tauri::AppHandle, edge: DockEdge, area: &NSRect, along: f64) {
    let rect = rect_at_edge(edge, area, mark_size(edge), along, 0.0);
    let Some(state) = app.try_state::<ManagedEdge>() else {
        return;
    };
    if let Ok(mut g) = state.inner.lock() {
        if state.mark_shown.load(Ordering::SeqCst) && g.mark == Some(rect) {
            return;
        }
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
        g.grip = None;
    };
    catch_clicks(app, false);
}

/// 清单展开时把仍可见的墨痕保持在清单之上
fn raise_mark(app: &tauri::AppHandle) {
    let shown = app
        .try_state::<ManagedEdge>()
        .is_some_and(|s| s.mark_shown.load(Ordering::SeqCst));
    if !shown {
        return;
    }
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        with_window(&win, |ns_window, _| ns_window.orderFrontRegardless());
    }
}

/// 鼠标在墨痕上时由它接着，免得拖它的同时拖到了底下的软件；挪开就放行
fn catch_clicks(app: &tauri::AppHandle, on: bool) {
    let changed = app
        .try_state::<ManagedEdge>()
        .and_then(|s| {
            let mut g = s.inner.lock().ok()?;
            let was = std::mem::replace(&mut g.catching, on);
            if on && !was {
                g.front_app = hotkey::get_foreground_hwnd();
            }
            Some(was != on)
        })
        .unwrap_or(false);
    if let (true, Some(win)) = (changed, app.get_webview_window(MARK_WINDOW_LABEL)) {
        with_window(&win, |ns_window, _| ns_window.setIgnoresMouseEvents(!on));
    }
}

/// 看着墨痕被按下、拖动、松开。归它管的这一刻返回 true，别的事都先放一放
fn drag_mark(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    dock: &ManagedDock,
    state: &ManagedEdge,
    persist: &Persist,
) -> bool {
    let (at, down) = pointer();
    let shown = state.mark_shown.load(Ordering::SeqCst);
    let Ok(mut g) = state.inner.lock() else {
        return false;
    };
    let pressed_now = track_press(&mut g.was_down, down);
    let mark = g.mark.filter(|_| shown);
    let over = mark.is_some_and(|r| contains(&r, at, 1.0));
    let moved = g.last_at.replace(at) != Some(at);
    state.near.store(
        g.grip.is_some()
            || over
            || (moved && mark.is_some_and(|r| contains(&r, at, NEAR))),
        Ordering::SeqCst,
    );
    g.just_dropped &= over;
    // 按下就甩开时，这一眼鼠标已经不在上面了，按上一眼的位置算
    let from = if over { Some(at) } else { g.last_over };
    g.last_over = over.then_some(at);
    if let (true, Some(from), Some(r)) = (pressed_now, from, mark) {
        let offset = if r.size.width > r.size.height {
            from.x - r.origin.x
        } else {
            r.origin.y + r.size.height - from.y
        };
        g.grip = Some(Grip { from, offset, moving: false });
    }
    let Some(mut grip) = g.grip else {
        drop(g);
        catch_clicks(app, over);
        return false;
    };
    let front_app = g.front_app;

    if !down {
        let was_moving = grip.moving;
        g.grip = None;
        g.just_dropped = was_moving;
        g.touched_since = None;
        drop(g);
        if was_moving {
            settle(app, win, dock, state, persist);
            hotkey::restore_foreground_hwnd(front_app, 0); // 点它一下会把 TODOT 带到前台
        } else {
            open(app, true);
        }
        return true;
    }
    if !grip.moving {
        if (at.x - grip.from.x).hypot(at.y - grip.from.y) < DRAG_START {
            return true;
        }
        grip.moving = true;
        g.grip = Some(grip);
        drop(g);
        // 清单开着就先收掉，手里只留墨痕
        dock.anim_gen.fetch_add(1, Ordering::SeqCst);
        dock.animating.store(false, Ordering::SeqCst);
        if let Ok(mut d) = dock.inner.lock() {
            d.retracted = true;
            d.outside_since = None;
        }
        with_window(win, |ns_window, _| {
            ns_window.orderOut(None);
            ns_window.setAlphaValue(1.0);
        });
        hold_look(app, true);
    } else {
        drop(g);
    }

    let now = dock.inner.lock().map_or(DockEdge::None, |d| d.edge);
    let spot = MainThreadMarker::new().and_then(|m| {
        let all = all_screen_areas(m);
        let screen = screen_under(at, &all, m)?;
        let (edge, along) = dragged_to(at, &screen, &all, now, grip.offset)?;
        Some((edge, along, screen.visible))
    });
    if let Some((edge, along, area)) = spot {
        if let Ok(mut d) = dock.inner.lock() {
            d.edge = edge;
        }
        let rect = rect_at_edge(edge, &area, mark_size(edge), along, 0.0);
        if let Ok(mut g) = state.inner.lock() {
            g.along = Some(along);
            g.mark = Some(rect);
        }
        if let Some(mark_win) = app.get_webview_window(MARK_WINDOW_LABEL) {
            with_window(&mark_win, |ns_window, _| ns_window.setFrame_display(rect, true));
        }
        if edge != now {
            refresh_mark(app, Some(edge));
        }
    }
    true
}

/// 松手了：记住新地方，藏着的清单也挪到它旁边，下回启动还在这儿
fn settle(
    app: &tauri::AppHandle,
    win: &WebviewWindow,
    dock: &ManagedDock,
    state: &ManagedEdge,
    persist: &Persist,
) {
    hold_look(app, false);
    let edge = dock.inner.lock().map_or(DockEdge::None, |d| d.edge);
    let along = state.inner.lock().ok().and_then(|g| g.along).unwrap_or(0.5);
    dock.touch_programmatic();
    with_window(win, |ns_window, main_thread| {
        if let Some(area) = area_for_edge(edge, pointer().0, main_thread) {
            ns_window.setFrameOrigin(panel_home(edge, &area, ns_window.frame().size, along));
        }
    });
    notify_frontend_dock(win, edge, false);
    if let Some((x, y)) = top_left(win) {
        persist(edge, Some(along), x, y);
    }
}

fn hold_look(app: &tauri::AppHandle, on: bool) {
    if let Some(win) = app.get_webview_window(MARK_WINDOW_LABEL) {
        let _ = win.eval(&format!("window.__todotHeld && window.__todotHeld({on});"));
    }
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

fn ease_out_cubic(t: f64) -> f64 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

fn ease_in_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// 基于真实时钟平滑滑出 / 滑回并伴随透明度渐显渐隐；中途被打断立即让位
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
    let total = Duration::from_millis(if opening { 220 } else { 190 });
    thread::spawn(move || {
        let started = Instant::now();
        let pending = Arc::new(AtomicBool::new(false));
        loop {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            if started.elapsed() >= total {
                break;
            }
            if !pending.swap(true, Ordering::SeqCst) {
                let (w, gen_c, done) = (win.clone(), Arc::clone(&gen), Arc::clone(&pending));
                if win
                    .run_on_main_thread(move || {
                        if gen_c.load(Ordering::SeqCst) == my_gen {
                            let t = (started.elapsed().as_secs_f64() / total.as_secs_f64())
                                .clamp(0.0, 1.0);
                            let open = if opening {
                                ease_out_cubic(t)
                            } else {
                                1.0 - ease_in_out_cubic(t)
                            };
                            with_window(&w, |ns_window, _| {
                                ns_window.setAlphaValue(open);
                                ns_window.setFrameOrigin(slide_from(
                                    edge,
                                    NSPoint::new(home_x, home_y),
                                    1.0 - open,
                                ));
                            });
                        }
                        done.store(false, Ordering::SeqCst);
                    })
                    .is_err()
                {
                    pending.store(false, Ordering::SeqCst);
                    return;
                }
            }
            thread::sleep(Duration::from_millis(8));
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
        with_window(&win, |ns_window, main_thread| {
            let Some(area) = area_for_edge(edge, pointer().0, main_thread) else {
                return;
            };
            if !by_mouse {
                hide_mark(&handle);
            }
            let home = panel_home(edge, &area, ns_window.frame().size, along);
            if !ns_window.isVisible() {
                ns_window.setAlphaValue(0.0);
                ns_window.setFrameOrigin(slide_from(edge, home, 1.0));
            }
            ns_window.orderFrontRegardless();
            if by_mouse {
                raise_mark(&handle);
            }
            notify_frontend_dock(&win, edge, false);
            glide(&handle, &win, edge, home, true, move |app, ns_window| {
                ns_window.setAlphaValue(1.0);
                ns_window.setFrameOrigin(home);
                if by_mouse {
                    raise_mark(app);
                }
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

/// 清单缩回屏边，只剩墨痕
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
    if let Some(area) = area_for_edge(edge, pointer().0, main_thread) {
        show_mark(app, edge, &area, along);
    }
}

fn tick(app: &tauri::AppHandle, persist: &Persist) {
    let (Some(win), Some(dock), Some(state)) = (
        app.get_webview_window("main"),
        app.try_state::<ManagedDock>(),
        app.try_state::<ManagedEdge>(),
    ) else {
        return;
    };
    if drag_mark(app, &win, &dock, &state, persist) || dock.animating.load(Ordering::SeqCst) {
        return;
    }
    let (mouse, down) = pointer();
    if down {
        // 正拖着清单走，墨痕别留在原地
        if dock.inner.lock().is_ok_and(|g| g.pending_snap_check) {
            hide_mark(app);
        }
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
                        if g.just_dropped || !contains(&rect, mouse, 1.0) {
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

        if !enabled || !ns_window.isVisible() {
            hide_mark(app);
            return;
        }
        if ns_window.alphaValue() < 1.0 {
            ns_window.setAlphaValue(1.0); // 动画半路被打断，别留个半透明的
        }
        let all_screens = all_screen_areas(main_thread);
        // 不在任何一块屏上（那块屏拔了）就挪到鼠标这块来
        let own = ns_window.screen().map(|s| ScreenArea {
            frame: s.frame(),
            visible: s.visibleFrame(),
        });
        let Some(cur_screen) = own.or_else(|| screen_under(mouse, &all_screens, main_thread)) else {
            return;
        };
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
            // 还在墨痕旁边原来的位置上（启动时放回去的），就别重新量，量出来的没有存的准
            let kept = state.inner.lock().ok().and_then(|g| g.along).filter(|a| {
                let home = panel_home(found, &area, frame.size, *a);
                found == edge && (home.x - frame.origin.x).hypot(home.y - frame.origin.y) < 1.5
            });
            let along = (found != DockEdge::None)
                .then(|| kept.unwrap_or_else(|| along_of(found, &area, &frame)));
            if let Ok(mut g) = state.inner.lock() {
                g.along = along;
            }
            if let Some(along) = along {
                ns_window.setFrameOrigin(panel_home(found, &area, frame.size, along));
            }
            notify_frontend_dock(&win, found, false);
            if let Some((x, y)) = top_left(&win) {
                persist(found, along, x, y);
            }
            return;
        }
        if edge == DockEdge::None {
            hide_mark(app);
            return;
        }
        if is_inner_seam(edge, &cur_screen, &all_screens) {
            hide_mark(app);
            if let Ok(mut g) = dock.inner.lock() {
                g.edge = DockEdge::None;
                g.retracted = false;
                g.outside_since = None;
            }
            if let Ok(mut g) = state.inner.lock() {
                g.along = None;
            }
            notify_frontend_dock(&win, DockEdge::None, false);
            if let Some((x, y)) = top_left(&win) {
                persist(DockEdge::None, None, x, y);
            }
            return;
        }

        // 展开着：清单紧贴屏边；鼠标在抓手上时抓手与清单并行显示，鼠标在清单上且不在抓手上时隐藏抓手
        let (known, placed) = state
            .inner
            .lock()
            .map(|mut g| (g.along, std::mem::replace(&mut g.placed, true)))
            .unwrap_or((None, true));
        let along = known.unwrap_or_else(|| along_of(edge, &area, &frame));
        if known.is_none() || !placed {
            if let Ok(mut g) = state.inner.lock() {
                g.along = Some(along);
            }
            dock.touch_programmatic();
            ns_window.setFrameOrigin(panel_home(edge, &area, frame.size, along));
        }

        // 鼠标在抓手上：抓手浮在清单之上并行显示；移入清单：隐藏抓手；都挪开一会儿后收起清单只留抓手
        let in_panel = contains(&frame, mouse, 6.0);
        let viewer_open = crate::viewer::is_open(app);
        let mark_box = rect_at_edge(edge, &area, mark_size(edge), along, 0.0);
        let mark_pad = if state.mark_shown.load(Ordering::SeqCst) {
            2.0
        } else {
            0.0
        };
        let on_mark = !viewer_open && contains(&mark_box, mouse, mark_pad);
        let inside = in_panel || on_mark;
        let is_key = ns_window.isKeyWindow();
        let awaiting = state
            .inner
            .lock()
            .map(|mut g| {
                if Instant::now() >= grace {
                    g.await_entry &= is_key;
                }
                g.await_entry &= !inside;
                g.await_entry
            })
            .unwrap_or(false);
        let busy = ns_window.attachedSheet().is_some() || (is_key && editing) || viewer_open;
        match expanded_mark_action(on_mark, in_panel, busy, awaiting) {
            ExpandedMarkAction::Show => show_mark(app, edge, &area, along),
            ExpandedMarkAction::Hide => hide_mark(app),
            ExpandedMarkAction::Keep => {}
        }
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
    F: Fn(DockEdge, Option<f64>, i32, i32) + Send + Sync + 'static,
{
    let persist = Arc::new(persist);
    let waiting = Arc::new(AtomicBool::new(false));
    thread::spawn(move || loop {
        let near = app
            .try_state::<ManagedEdge>()
            .is_some_and(|s| s.near.load(Ordering::SeqCst));
        thread::sleep(Duration::from_millis(if near { 16 } else { 80 }));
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
        // 主线程正忙、上一回还没轮到，就别再往后排
        if waiting.swap(true, Ordering::SeqCst) {
            continue;
        }
        let (handle, persist, done) = (app.clone(), Arc::clone(&persist), Arc::clone(&waiting));
        let _ = app.run_on_main_thread(move || {
            done.store(false, Ordering::SeqCst);
            tick(&handle, persist.as_ref());
        });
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
        let left = panel_home(DockEdge::Left, &area(), size, 0.5);
        assert_eq!(left.x, 1920.0);
        let right = panel_home(DockEdge::Right, &area(), size, 0.5);
        assert_eq!(right.x + 340.0, 3840.0);
        let top = panel_home(DockEdge::Top, &area(), size, 0.5);
        assert_eq!(top.y + 580.0, 1050.0);
    }

    #[test]
    fn mark_reaches_both_ends_and_aligns_with_the_panel() {
        let size = NSSize::new(340.0, 580.0);
        for along in [0.0, 0.02, 0.5, 1.0] {
            let mark = rect_at_edge(DockEdge::Right, &area(), mark_size(DockEdge::Right), along, 0.0);
            let panel = panel_home(DockEdge::Right, &area(), size, along);
            assert!(panel.y >= 76.0 && panel.y + 580.0 <= 1050.0);
            assert!(mark.origin.y >= panel.y && mark.origin.y + MARK_LONG <= panel.y + 580.0);
        }
        let top = rect_at_edge(DockEdge::Right, &area(), mark_size(DockEdge::Right), 0.0, 0.0);
        assert_eq!(top.origin.y + MARK_LONG, 1050.0);
        let bottom = rect_at_edge(DockEdge::Right, &area(), mark_size(DockEdge::Right), 1.0, 0.0);
        assert_eq!(bottom.origin.y, 76.0);
    }

    #[test]
    fn dragged_mark_follows_the_pointer_to_the_nearest_edge() {
        let only = ScreenArea { frame: area(), visible: area() };
        let at = |x, y, now| dragged_to(NSPoint::new(x, y), &only, &[only], now, 40.0).unwrap();
        // 顺着右边往上拖：按住的那一点始终在鼠标底下
        let (edge, along) = at(3830.0, 800.0, DockEdge::Right);
        assert!(edge == DockEdge::Right);
        let mark = rect_at_edge(edge, &area(), mark_size(edge), along, 0.0);
        assert!((mark.origin.y + MARK_LONG - 40.0 - 800.0).abs() <= 0.5);
        // 横穿到左边、拖到顶上
        assert!(at(2000.0, 500.0, DockEdge::Right).0 == DockEdge::Left);
        assert!(at(2900.0, 1040.0, DockEdge::Right).0 == DockEdge::Top);
        // 屏角附近不来回跳
        assert!(at(3825.0, 1040.0, DockEdge::Right).0 == DockEdge::Right);
        assert!(at(3825.0, 1040.0, DockEdge::Top).0 == DockEdge::Top);
        // 拖过头也停在两端
        assert_eq!(at(3839.0, 60.0, DockEdge::Right).1, 1.0);
    }

    #[test]
    fn position_along_the_edge_survives_a_round_trip() {
        let size = NSSize::new(340.0, 580.0);
        for edge in [DockEdge::Left, DockEdge::Right, DockEdge::Top] {
            let r = rect_at_edge(edge, &area(), size, 0.6, 0.0);
            assert!((along_of(edge, &area(), &r) - 0.6).abs() < 2e-3); // 位置取整到点
        }
    }

    fn side_by_side() -> [ScreenArea; 2] {
        let left = ScreenArea {
            frame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1920.0, 1080.0)),
            visible: NSRect::new(NSPoint::new(0.0, 76.0), NSSize::new(1920.0, 974.0)),
        };
        let right = ScreenArea {
            frame: NSRect::new(NSPoint::new(1920.0, 0.0), NSSize::new(1920.0, 1080.0)),
            visible: NSRect::new(NSPoint::new(1920.0, 76.0), NSSize::new(1920.0, 974.0)),
        };
        [left, right]
    }

    #[test]
    fn dragging_skips_the_seam_between_monitors() {
        let all = side_by_side();
        let at = |x, y, screen: usize, now| {
            dragged_to(NSPoint::new(x, y), &all[screen], &all, now, 40.0).map(|s| s.0)
        };
        // 右屏最左、左屏最右都是接缝：落到顶上，不落在两屏中间
        assert!(at(1930.0, 700.0, 1, DockEdge::Right) == Some(DockEdge::Top));
        assert!(at(1910.0, 700.0, 0, DockEdge::Left) == Some(DockEdge::Top));
        // 外侧照常
        assert!(at(3830.0, 500.0, 1, DockEdge::Top) == Some(DockEdge::Right));
        assert!(at(10.0, 500.0, 0, DockEdge::Top) == Some(DockEdge::Left));
        // 三面都挨着别的屏，没处可贴
        let mid = all[1].frame;
        let near = |dx: f64, dy: f64| {
            let frame = NSRect::new(NSPoint::new(mid.origin.x + dx, mid.origin.y + dy), mid.size);
            ScreenArea { frame, visible: frame }
        };
        let boxed = [all[0], all[1], near(1920.0, 0.0), near(0.0, 1080.0)];
        assert!(dragged_to(NSPoint::new(2500.0, 500.0), &boxed[1], &boxed, DockEdge::Top, 40.0).is_none());
    }

    #[test]
    fn shared_seam_between_monitors_is_not_an_outer_edge() {
        let all = side_by_side();
        let [left, right] = all;
        assert!(is_inner_seam(DockEdge::Right, &left, &all));
        assert!(is_inner_seam(DockEdge::Left, &right, &all));
        assert!(!is_inner_seam(DockEdge::Left, &left, &all));
        assert!(!is_inner_seam(DockEdge::Right, &right, &all));
        let chosen = resolve_outer_area(DockEdge::Left, right, &all, NSPoint::new(2600.0, 500.0));
        assert!(rects_equal(&chosen.frame, &left.frame));
    }
}
