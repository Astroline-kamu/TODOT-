mod alert;
mod autostart;
mod clipboard;
mod dock;
mod hotkey;
mod instance;
mod models;
mod overlay;
#[cfg(target_os = "macos")]
mod edge;
#[cfg(target_os = "windows")]
mod edge_win;
#[cfg(target_os = "macos")]
mod screen;
mod spotlight;
mod storage;
mod viewer;

use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    LogicalSize, Manager, RunEvent, State, WebviewWindow, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;

use crate::alert::{ManagedAlert, ALERT_WINDOW_LABEL};
use crate::viewer::{ManagedViewer, ViewerImage, VIEWER_WINDOW_LABEL};
use crate::dock::{DockEdge, ManagedDock};
use crate::hotkey::{
    HotkeyManager, HotkeySlot, ManagedHotkey, QuickAddSession, SummonSession,
};
use crate::models::{
    AlertPayload, AlertTaskItem, AppSettings, AppStateData, BackupResult, ClipboardStagedItem,
    HotkeyStatuses, HotkeyUpdateResult, NoteImage, NoteImagePlace, PendingAttachmentInput, QuickDraft, ReviewAnalytics,
    StorageInfo, SwitchDirResult, TagNotesPayload, UndoResult, UpdateItemPatch,
    UpdateSettingsPatch,
};
use crate::spotlight::{ManagedSpotlight, QUICK_ADD_WINDOW_LABEL};
use crate::storage::TodoStorage;

const WIN_WIDTH_DEFAULT: f64 = 340.0;
const WIN_HEIGHT_DEFAULT: f64 = 580.0;
const WIN_HEIGHT_SHADED: f64 = 90.0;

struct ManagedStore(Mutex<TodoStorage>);

/// 铺满之前窗口在哪、多大；macOS 直接记系统坐标，别处是外框左上角加内容大小（物理像素）
#[cfg(target_os = "macos")]
type PlainFrame = objc2_foundation::NSRect;
#[cfg(not(target_os = "macos"))]
type PlainFrame = (i32, i32, u32, u32);

struct WindowAnimState {
    gen: Arc<AtomicU64>,
    animating: Arc<AtomicBool>,
    applying_vibrancy: Arc<AtomicBool>,
    /// 手正拖着窗口边，毛玻璃暂时换成了实底
    #[cfg(target_os = "windows")]
    holding_glass: Arc<AtomicBool>,
    plain: Mutex<Option<PlainFrame>>,
    current_height: Arc<Mutex<f64>>,
    /// 没收成一条时的高
    expanded_height: Mutex<f64>,
}

impl WindowAnimState {
    fn new(settings: &AppSettings) -> Self {
        let (_, tall) = plain_size(settings);
        Self {
            gen: Arc::new(AtomicU64::new(0)),
            animating: Arc::new(AtomicBool::new(false)),
            applying_vibrancy: Arc::new(AtomicBool::new(false)),
            #[cfg(target_os = "windows")]
            holding_glass: Arc::new(AtomicBool::new(false)),
            plain: Mutex::new(None),
            current_height: Arc::new(Mutex::new(if settings.shaded {
                WIN_HEIGHT_SHADED
            } else {
                tall
            })),
            expanded_height: Mutex::new(tall),
        }
    }

    /// 停下正在走的收起 / 展开，高度就此算作 `height`
    fn settle(&self, height: f64) {
        self.gen.fetch_add(1, Ordering::SeqCst);
        self.animating.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.current_height.lock() {
            *g = height;
        }
    }

    fn tall(&self) -> f64 {
        self.expanded_height.lock().map(|g| *g).unwrap_or(WIN_HEIGHT_DEFAULT)
    }

    fn set_tall(&self, height: f64) {
        if let Ok(mut g) = self.expanded_height.lock() {
            *g = height;
        }
    }
}

/// 设置里存的窗口大小（没收起、没铺满时的）
fn plain_size(settings: &AppSettings) -> (f64, f64) {
    (
        settings.window_width.clamp(300.0, 960.0),
        settings.window_height.clamp(320.0, 1200.0),
    )
}

#[cfg(target_os = "windows")]
mod win_acrylic {
    use std::ffi::c_void;

    #[repr(C)]
    struct MARGINS {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[repr(C)]
    struct DWM_BLURBEHIND {
        dw_flags: u32,
        f_enable: i32,
        h_rgn_blur: isize,
        f_transition_on_maximized: i32,
    }

    #[repr(C)]
    struct ACCENT_POLICY {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WINDOWCOMPOSITIONATTRIBDATA {
        attrib: u32,
        pv_data: *mut c_void,
        cb_data: usize,
    }

    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(isize, *mut WINDOWCOMPOSITIONATTRIBDATA) -> i32;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmEnableBlurBehindWindow(hwnd: isize, blur_behind: *const DWM_BLURBEHIND) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const MARGINS) -> i32;
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[repr(C)]
    #[derive(Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MONITORINFO) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
        fn ClientToScreen(hwnd: isize, lp_point: *mut POINT) -> i32;
        fn GetCursorPos(lp_point: *mut POINT) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        #[cfg(target_pointer_width = "64")]
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        #[cfg(target_pointer_width = "64")]
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        #[cfg(target_pointer_width = "32")]
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
        #[cfg(target_pointer_width = "32")]
        fn SetWindowLongW(hwnd: isize, n_index: i32, dw_new_long: i32) -> i32;
    }

    pub fn ensure_shown(hwnd: isize) {
        const SW_SHOW: i32 = 5;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt) != 0 {
                return Some((pt.x, pt.y));
            }
        }
        None
    }

    /// 获取窗口当前所在显示器的可用工作区（物理像素，自动避开任务栏），供无边框全屏铺满使用
    pub fn current_monitor_work_rect(hwnd: isize) -> Option<(i32, i32, u32, u32)> {
        unsafe {
            let hmon = MonitorFromWindow(hwnd, 2 /* MONITOR_DEFAULTTONEAREST */);
            if hmon == 0 {
                return None;
            }
            let mut info = MONITORINFO {
                cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                rc_monitor: RECT::default(),
                rc_work: RECT::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(hmon, &mut info) != 0 {
                let r = info.rc_work;
                let w = (r.right - r.left).max(320) as u32;
                let h = (r.bottom - r.top).max(240) as u32;
                return Some((r.left, r.top, w, h));
            }
        }
        None
    }

    /// 获取窗口外框到客户区左上角的隐形缩放边框偏移 (dx, dy)，用于全屏时让可见内容严丝合缝贴齐工作区
    pub fn client_frame_inset(hwnd: isize) -> (i32, i32) {
        unsafe {
            let mut wr = RECT::default();
            let mut pt = POINT::default();
            if GetWindowRect(hwnd, &mut wr) != 0 && ClientToScreen(hwnd, &mut pt) != 0 {
                return ((pt.x - wr.left).clamp(0, 24), (pt.y - wr.top).clamp(0, 48));
            }
        }
        (0, 0)
    }

    /// 全屏铺满时取消 Win11 圆角裁切，还原时恢复圆角
    pub fn set_corner_round(hwnd: isize, rounded: bool) {
        let pref: u32 = if rounded { 2 /* DWMWCP_ROUND */ } else { 1 /* DWMWCP_DONOTROUND */ };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &pref as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    /// 让主窗口只常驻系统托盘（最小化通知区域面板），绝不在 Windows 任务栏占页签：
    /// 结合 `WS_EX_TOOLWINDOW` + 清除 `WS_EX_APPWINDOW`，即使反复 hide / show 也不会重新冒出任务栏图标。
    pub fn set_tool_window_no_taskbar(hwnd: isize) {
        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
        const WS_EX_APPWINDOW: isize = 0x0004_0000;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_FRAMECHANGED: u32 = 0x0020;

        unsafe {
            #[cfg(target_pointer_width = "64")]
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            #[cfg(target_pointer_width = "32")]
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as isize;

            let next = (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
            if next != ex {
                #[cfg(target_pointer_width = "64")]
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                #[cfg(target_pointer_width = "32")]
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);

                let _ = SetWindowPos(
                    hwnd,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const u8) -> isize;
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
    }

    unsafe fn set_composition(hwnd: isize, state: u32, flags: u32, rgba: (u8, u8, u8, u8)) {
        let mut hmod = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if hmod == 0 {
            hmod = LoadLibraryA(b"user32.dll\0".as_ptr());
        }
        if hmod == 0 {
            return;
        }
        let proc = GetProcAddress(hmod, b"SetWindowCompositionAttribute\0".as_ptr());
        if proc.is_null() {
            return;
        }
        let func: SetWindowCompositionAttributeFn = std::mem::transmute(proc);
        let gradient = (rgba.0 as u32)
            | ((rgba.1 as u32) << 8)
            | ((rgba.2 as u32) << 16)
            | ((rgba.3 as u32) << 24);
        let mut policy = ACCENT_POLICY {
            accent_state: state,
            accent_flags: flags,
            gradient_color: gradient,
            animation_id: 0,
        };
        let mut data = WINDOWCOMPOSITIONATTRIBDATA {
            attrib: 19, // WCA_ACCENT_POLICY
            pv_data: &mut policy as *mut _ as *mut c_void,
            cb_data: std::mem::size_of::<ACCENT_POLICY>(),
        };
        let _ = func(hwnd, &mut data);
    }

    /// 拖边改大小时垫在底下的实色，与界面的 --surface 同色（ACCENT_ENABLE_GRADIENT = 1）
    pub fn set_solid_ground(hwnd: isize, is_dark: bool) {
        let ground = if is_dark { (21, 23, 26, 255) } else { (233, 232, 227, 255) };
        unsafe { set_composition(hwnd, 1, 2, ground) }
    }

    /// 在 Windows 10/11 上真正启用跨窗口实时毛玻璃（ACCENT_ENABLE_ACRYLICBLURBEHIND = 4），
    /// 即使窗口失焦悬浮在其它软件上方，背后内容依然保持实时高斯毛玻璃模糊。
    pub fn set_frosted_glass(hwnd: isize, enabled: bool, is_dark: bool) {
        unsafe {
            // 1. 先清除 tao 透明窗口初始化时注入的空 DwmEnableBlurBehindWindow 区域
            let bb = DWM_BLURBEHIND {
                dw_flags: 1, // DWM_BB_ENABLE
                f_enable: 0,
                h_rgn_blur: 0,
                f_transition_on_maximized: 0,
            };
            let _ = DwmEnableBlurBehindWindow(hwnd, &bb);

            // 2. 系统边框只在实底时铺满整窗。开毛玻璃时必须收回去：
            //    铺着的话 DWM 会把边框画在亚克力上面，背后的窗口几乎透不出来
            let inset = if enabled { 0 } else { -1 };
            let margins = MARGINS {
                cx_left_width: inset,
                cx_right_width: inset,
                cy_top_height: inset,
                cy_bottom_height: inset,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

            // Windows 11 原生小圆角
            let corner_pref: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &corner_pref as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            // 清除可能残留的 Win11 SystemBackdrop（避免与 SWCA Acrylic 冲突）
            let backdrop_none: u32 = 1; // DWMSBT_NONE
            let _ = DwmSetWindowAttribute(
                hwnd,
                38, // DWMWA_SYSTEMBACKDROP_TYPE
                &backdrop_none as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            let dark_flag: u32 = if is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                20, // DWMWA_USE_IMMERSIVE_DARK_MODE
                &dark_flag as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            if enabled {
                // ACCENT_ENABLE_ACRYLICBLURBEHIND = 4（alpha >= 1 激活真亚克力高斯毛玻璃；flags = 0 避免无边框重影）
                let tint = if is_dark {
                    (14, 16, 19, 138)
                } else {
                    (234, 233, 228, 160)
                };
                // 先重置再重新应用 + SWP_FRAMECHANGED，强制 Win11 DWM 按最新窗口尺寸重建整块毛玻璃纹理（避免拉高后下半截黑底断层）
                set_composition(hwnd, 0, 0, (0, 0, 0, 0));
                set_composition(hwnd, 4, 0, tint);
                const SWP_NOSIZE: u32 = 0x0001;
                const SWP_NOMOVE: u32 = 0x0002;
                const SWP_NOZORDER: u32 = 0x0004;
                const SWP_NOACTIVATE: u32 = 0x0010;
                const SWP_FRAMECHANGED: u32 = 0x0020;
                let _ = SetWindowPos(
                    hwnd,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            } else {
                // ACCENT_DISABLED = 0
                set_composition(hwnd, 0, 0, (0, 0, 0, 0));
            }
        }
    }
    /// 为 Spotlight 弹窗设置 Windows 11 原生小圆角与深浅色边框（纯实底，无毛玻璃/透明断层）
    pub fn set_spotlight_solid(hwnd: isize, is_dark: bool) {
        unsafe {
            let corner_pref: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &corner_pref as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            let dark_flag: u32 = if is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                20, // DWMWA_USE_IMMERSIVE_DARK_MODE
                &dark_flag as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            let backdrop_none: u32 = 1; // DWMSBT_NONE
            let _ = DwmSetWindowAttribute(
                hwnd,
                38, // DWMWA_SYSTEMBACKDROP_TYPE
                &backdrop_none as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            set_composition(hwnd, 0, 0, (0, 0, 0, 0));
        }
    }
}

#[cfg(target_os = "macos")]
mod mac_glass {
    use std::sync::Mutex;
    use tauri::{Theme, WebviewWindow};
    use window_vibrancy::{
        apply_vibrancy, clear_vibrancy, NSVisualEffectMaterial, NSVisualEffectState,
    };

    /// 主窗口当前生效的 (毛玻璃开关, 深色主题)
    static APPLIED: Mutex<Option<(bool, bool)>> = Mutex::new(None);

    /// 让主窗口底下始终只有一层与主题匹配的毛玻璃，须在主线程调用。
    ///
    /// `apply_vibrancy` 每次都会新插一层视图且不撤旧层，所以只在开关或主题变化时重建，
    /// 重建前先清空；窗口缩放由视图自动跟随，无需重新应用。
    pub fn sync(window: &WebviewWindow, translucent: bool, is_dark: bool) {
        let wanted = Some((translucent, is_dark));
        match APPLIED.lock() {
            Ok(mut applied) if *applied != wanted => *applied = wanted,
            _ => return,
        }

        // 系统材质的深浅取决于应用外观，不设的话浅色系统下夜墨会透出浅色玻璃
        let _ = window.set_theme(Some(if is_dark { Theme::Dark } else { Theme::Light }));

        while matches!(clear_vibrancy(window), Ok(true)) {}
        if translucent {
            let material = if is_dark {
                NSVisualEffectMaterial::HudWindow
            } else {
                NSVisualEffectMaterial::Popover
            };
            let state = Some(NSVisualEffectState::Active);
            // 圆角与 styles.css 的 .todo-widget 保持一致
            if apply_vibrancy(window, material, state, Some(6.0)).is_err() {
                if let Ok(mut applied) = APPLIED.lock() {
                    *applied = None;
                }
            }
        }
    }
}

pub(crate) fn apply_windows_no_taskbar(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        let _ = window.set_skip_taskbar(true);
        if let Ok(hwnd) = window.hwnd() {
            win_acrylic::set_tool_window_no_taskbar(hwnd.0 as isize);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

pub(crate) fn show_main_focused(window: &WebviewWindow) {
    apply_windows_no_taskbar(window);
    let _ = window.show();
    let _ = window.unminimize();
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        win_acrylic::ensure_shown(hwnd.0 as isize);
    }
    apply_windows_no_taskbar(window);
    hotkey::force_foreground_hwnd(window_hwnd(window));
    let _ = window.set_focus();
}

fn apply_spotlight_glass(window: &WebviewWindow, theme: &str) {
    let is_dark = theme != "ceramic";

    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = window.hwnd() {
            win_acrylic::set_spotlight_solid(hwnd.0 as isize, is_dark);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_dark);
    }
}
/// 跨平台应用原生系统级毛玻璃（Windows 10/11 真 Acrylic 实时毛玻璃；macOS NSVisualEffectView 常驻模糊）
fn apply_vibrancy_effect(window: &WebviewWindow, translucent: bool, theme: &str) {
    let is_dark = theme != "ceramic";

    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = window.hwnd() {
            win_acrylic::set_frosted_glass(hwnd.0 as isize, translucent, is_dark);
        }
    }

    #[cfg(target_os = "macos")]
    {
        // 视图操作只能在主线程；收起/展开动画会从后台线程走到这里
        let win = window.clone();
        let _ = window.run_on_main_thread(move || mac_glass::sync(&win, translucent, is_dark));
    }
}

/// 记下窗口现在的大小，下次打开照旧。铺满是一时的，不记
fn keep_window_size(window: &WebviewWindow, width: f64, height: f64) {
    if window.state::<ManagedDock>().is_maximized() || width < 295.0 || height < 260.0 {
        return;
    }
    if let Ok(mut guard) = window.state::<ManagedStore>().0.lock() {
        guard.save_window_size(width, height);
    }
}

/// 手正拖着窗口边时，毛玻璃先换成同色的实底，松手再装回来。返回 false 是没人在拖
/// （快捷键、贴边、铺满这些一下子就改完的），由调用的地方当场重装。
///
/// 亚克力要按新尺寸重建，拖一步就得拆了重装一次：窗口一明一暗地闪，后面的画也被拖慢。
///
/// 客栈要把一扇窗凿大。老板娘不肯凿一寸糊一回纸，先挂了床旧被面挡着，
/// 等匠人收了锤子，才照最后的窗洞糊了张新的。被面一撤，屋里那位客人翻了个身，问怎么才天亮。
#[cfg(target_os = "windows")]
fn hold_glass(window: &WebviewWindow, translucent: bool, theme: &str) -> bool {
    if !edge_win::primary_down() {
        return false;
    }
    let holding = Arc::clone(&window.state::<WindowAnimState>().holding_glass);
    if holding.swap(true, Ordering::SeqCst) {
        return true; // 已经蒙上了，拖多少步都只蒙这一次
    }
    if translucent {
        let _ = window.eval("document.documentElement.classList.add('is-held');");
        if let Ok(hwnd) = window.hwnd() {
            win_acrylic::set_solid_ground(hwnd.0 as isize, theme != "ceramic");
        }
    }
    let win = window.clone();
    thread::spawn(move || {
        while edge_win::primary_down() {
            thread::sleep(Duration::from_millis(30));
        }
        // 松手时系统可能还要再改一次大小（贴到屏幕边上自动铺半边），等它落定
        thread::sleep(Duration::from_millis(60));
        let main = win.clone();
        let asked = win.run_on_main_thread(move || {
            main.state::<WindowAnimState>().holding_glass.store(false, Ordering::SeqCst);
            release_glass(&main);
        });
        if asked.is_err() {
            holding.store(false, Ordering::SeqCst);
        }
    });
    true
}

/// 松手了：照最后的尺寸装一次玻璃，记下大小，再让界面透回去
#[cfg(target_os = "windows")]
fn release_glass(window: &WebviewWindow) {
    let Ok(settings) = window.state::<ManagedStore>().0.lock().map(|g| g.settings().clone()) else {
        return;
    };
    if settings.translucent {
        let applying = Arc::clone(&window.state::<WindowAnimState>().applying_vibrancy);
        if !applying.swap(true, Ordering::SeqCst) {
            apply_vibrancy_effect(window, true, &settings.theme);
            applying.store(false, Ordering::SeqCst);
        }
    }
    let _ = window.eval("document.documentElement.classList.remove('is-held');");
    if settings.shaded {
        return;
    }
    if let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) {
        let size = size.to_logical::<f64>(scale);
        keep_window_size(window, size.width.round(), size.height.round());
    }
}

// ---- 主窗口的动作。界面只有一份：置顶、换大小、收起、铺满都只动窗口，一样归一样，互不牵连

fn pin_window(window: &WebviewWindow, on: bool) {
    let _ = window.set_always_on_top(on);
    // Windows 上这一下会把窗口的扩展样式整个重写，不补的话任务栏里会冒出图标
    apply_windows_no_taskbar(window);
}

/// 立刻换成设置里存的大小
fn resize_window(window: &WebviewWindow, anim: &WindowAnimState, settings: &AppSettings) {
    let (width, tall) = plain_size(settings);
    let (height, min_h) = if settings.shaded {
        (WIN_HEIGHT_SHADED, 88.0)
    } else {
        (tall, 320.0)
    };
    anim.set_tall(tall);
    anim.settle(height);
    anim.animating.store(true, Ordering::SeqCst);
    let _ = window.set_min_size(Some(LogicalSize::new(300.0, 88.0)));
    let _ = window.set_size(LogicalSize::new(width, height));
    let _ = window.set_min_size(Some(LogicalSize::new(300.0, min_h)));
    anim.animating.store(false, Ordering::SeqCst);
}

/// 当前显示器可用工作区的逻辑高度（全屏态下收起再展开时回到铺满高度）
fn current_work_logical_height(window: &WebviewWindow) -> Option<f64> {
    #[cfg(target_os = "macos")]
    {
        screen::visible_height(window)
    }
    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            if let Some((_, _, _, wh)) = win_acrylic::current_monitor_work_rect(hwnd.0 as isize) {
                let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
                return Some((f64::from(wh) / scale).round());
            }
        }
        let mon = window.current_monitor().ok().flatten()?;
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        Some((f64::from(mon.work_area().size.height) / scale).round())
    }
}

/// 收成一条或放下来，只动高度（全屏状态下保持全屏宽度收起/展开）
fn shade_window(
    app: &tauri::AppHandle,
    window: &WebviewWindow,
    anim: &WindowAnimState,
    settings: &AppSettings,
) {
    let is_max = app.state::<ManagedDock>().is_maximized();
    let (target_h, min_h) = if settings.shaded {
        (WIN_HEIGHT_SHADED, 88.0)
    } else if is_max {
        (
            current_work_logical_height(window).unwrap_or_else(|| anim.tall()),
            320.0,
        )
    } else {
        (anim.tall(), 320.0)
    };
    let (width, start_h) = match (window.inner_size(), window.scale_factor()) {
        (Ok(size), Ok(scale)) if size.width > 0 && size.height > 0 => (
            f64::from(size.width) / scale,
            f64::from(size.height) / scale,
        ),
        _ => (
            plain_size(settings).0,
            anim.current_height.lock().map(|g| *g).unwrap_or(target_h),
        ),
    };
    let (translucent, theme) = (settings.translucent, settings.theme.clone());
    let _ = window.set_min_size(Some(LogicalSize::new(300.0, 88.0)));

    let my_gen = anim.gen.fetch_add(1, Ordering::SeqCst) + 1;
    anim.animating.store(true, Ordering::SeqCst);
    let (gen, animating) = (Arc::clone(&anim.gen), Arc::clone(&anim.animating));
    let height = Arc::clone(&anim.current_height);
    let win = window.clone();

    thread::spawn(move || {
        const STEPS: u32 = 18;
        for step in 1..=STEPS {
            if gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            let t = f64::from(step) / f64::from(STEPS);
            let eased = 1.0 - (1.0 - t).powi(3);
            let h = (start_h + (target_h - start_h) * eased).round();
            if let Ok(mut g) = height.lock() {
                *g = h;
            }
            let _ = win.set_size(LogicalSize::new(width, h));
            if step < STEPS {
                thread::sleep(Duration::from_millis(12));
            }
        }
        if gen.load(Ordering::SeqCst) == my_gen {
            let _ = win.set_size(LogicalSize::new(width, target_h));
            if let Ok(mut g) = height.lock() {
                *g = target_h;
            }
            let _ = win.set_min_size(Some(LogicalSize::new(300.0, min_h)));
            if translucent {
                apply_vibrancy_effect(&win, true, &theme);
            }
            #[cfg(target_os = "windows")]
            if is_max {
                if let Ok(hwnd) = win.hwnd() {
                    win_acrylic::set_corner_round(hwnd.0 as isize, false);
                }
            }
            animating.store(false, Ordering::SeqCst);
        }
    });
}

/// 铺满所在的屏，或者回到铺满之前的位置和大小。进出铺满都走这里
fn fill_screen(app: &tauri::AppHandle, window: &WebviewWindow, fill: bool) {
    let (anim, dock) = (app.state::<WindowAnimState>(), app.state::<ManagedDock>());
    if dock.is_maximized() == fill {
        return;
    }
    let (translucent, theme) = app
        .state::<ManagedStore>()
        .0
        .lock()
        .map(|g| {
            let s = g.settings();
            (s.translucent, s.theme.clone())
        })
        .unwrap_or((true, "graphite".to_string()));

    if fill {
        // 收成一条的、还在放下来的，都按放下来的高度记，回来时才是完整的一张
        let shaded = is_shaded(app);
        let partial = shaded || anim.animating.load(Ordering::SeqCst);
        if shaded {
            let store = app.state::<ManagedStore>();
            let next = store.0.lock().ok().map(|mut g| g.update_settings(shade_patch(false)));
            if let Some(Ok(next)) = next {
                push_state_to_main(app, &next);
            }
        }
        anim.settle(anim.tall());
        let plain = plain_frame(window, partial.then(|| anim.tall()));
        if let Ok(mut g) = anim.plain.lock() {
            *g = plain;
        }
        anim.animating.store(true, Ordering::SeqCst);
        let _ = window.set_min_size(Some(LogicalSize::new(300.0, 320.0)));
        dock.set_maximized(true);
        dock::hide_edge_mark(app);
        cover_work_area(window);
        if translucent {
            apply_vibrancy_effect(window, true, &theme);
        }
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            apply_windows_no_taskbar(window);
            win_acrylic::set_corner_round(hwnd.0 as isize, false);
        }
        if let Some(work_h) = current_work_logical_height(window) {
            if let Ok(mut g) = anim.current_height.lock() {
                *g = work_h;
            }
        }
        anim.animating.store(false, Ordering::SeqCst);
    } else {
        let shaded = is_shaded(app);
        let plain = anim.plain.lock().ok().and_then(|mut g| g.take());
        anim.settle(if shaded { WIN_HEIGHT_SHADED } else { anim.tall() });
        anim.animating.store(true, Ordering::SeqCst);
        let _ = window.set_min_size(Some(LogicalSize::new(
            300.0,
            if shaded { 88.0 } else { 320.0 },
        )));
        put_plain_frame(window, plain, shaded);
        dock.set_maximized(false);
        if translucent {
            apply_vibrancy_effect(window, true, &theme);
        }
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            apply_windows_no_taskbar(window);
            win_acrylic::set_corner_round(hwnd.0 as isize, true);
        }
        anim.animating.store(false, Ordering::SeqCst);
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    dock.touch_programmatic();
    let _ = window.eval(&format!(
        "window.__todotMaximizeState && window.__todotMaximizeState({fill});"
    ));
}

/// 窗口此刻的位置和大小；给了 `tall` 就把高换成它，上边缘不动
fn plain_frame(window: &WebviewWindow, tall: Option<f64>) -> Option<PlainFrame> {
    #[cfg(target_os = "macos")]
    {
        let mut frame = screen::frame(window)?;
        if let Some(tall) = tall {
            frame.origin.y += frame.size.height - tall;
            frame.size.height = tall;
        }
        Some(frame)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let (pos, size) = (window.outer_position().ok()?, window.inner_size().ok()?);
        let scale = window.scale_factor().unwrap_or(1.0);
        let height = tall.map_or(size.height, |h| (h * scale).round() as u32);
        Some((pos.x, pos.y, size.width, height))
    }
}

fn put_plain_frame(window: &WebviewWindow, plain: Option<PlainFrame>, shaded: bool) {
    let Some(plain) = plain else {
        let h = if shaded { WIN_HEIGHT_SHADED } else { WIN_HEIGHT_DEFAULT };
        let _ = window.set_size(LogicalSize::new(WIN_WIDTH_DEFAULT, h));
        let _ = window.center();
        return;
    };
    #[cfg(target_os = "macos")]
    let seen = {
        let mut frame = plain;
        if shaded {
            frame.origin.y += frame.size.height - WIN_HEIGHT_SHADED;
            frame.size.height = WIN_HEIGHT_SHADED;
        }
        screen::put_frame(window, frame)
    };
    #[cfg(not(target_os = "macos"))]
    let seen = {
        let (x, y, width, height) = plain;
        let scale = window.scale_factor().unwrap_or(1.0);
        let h = if shaded {
            (WIN_HEIGHT_SHADED * scale).round() as u32
        } else {
            height.max(260)
        };
        let _ = window.set_size(tauri::PhysicalSize::new(width.max(300), h.max(88)));
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        is_position_on_any_monitor(window, x, y)
    };
    // 铺着的工夫那块屏拔掉了
    if !seen {
        let _ = window.center();
    }
}

/// 铺满窗口所在那块屏的可用区域，让开任务栏、菜单栏和程序坞
fn cover_work_area(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    screen::fill(window);
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        let hwnd = hwnd.0 as isize;
        if let Some((x, y, width, height)) = win_acrylic::current_monitor_work_rect(hwnd) {
            let (dx, dy) = win_acrylic::client_frame_inset(hwnd);
            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
            let _ = window.set_position(tauri::PhysicalPosition::new(x - dx, y - dy));
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = window.maximize();
}

fn shade_patch(shaded: bool) -> UpdateSettingsPatch {
    UpdateSettingsPatch {
        shaded: Some(shaded),
        ..Default::default()
    }
}

/// 改设置，再把变了的那几样落到主窗口上
fn change_settings(
    app: &tauri::AppHandle,
    window: &WebviewWindow,
    patch: UpdateSettingsPatch,
) -> Result<AppStateData, String> {
    let store = app.state::<ManagedStore>();
    let (before, next) = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        (guard.settings().clone(), guard.update_settings(patch)?)
    };
    apply_settings_change(app, window, &before, &next.settings);
    Ok(next)
}

/// 哪一样设置变了，就只动窗口的哪一样：置顶不碰大小，换色不碰位置
fn apply_settings_change(
    app: &tauri::AppHandle,
    window: &WebviewWindow,
    before: &AppSettings,
    now: &AppSettings,
) {
    let (anim, dock) = (app.state::<WindowAnimState>(), app.state::<ManagedDock>());
    if before.always_on_top != now.always_on_top {
        pin_window(window, now.always_on_top);
    }
    if (before.translucent, &before.theme) != (now.translucent, &now.theme) {
        apply_vibrancy_effect(window, now.translucent, &now.theme);
    }
    let resized = plain_size(before) != plain_size(now);
    if before.shaded != now.shaded {
        if resized {
            anim.set_tall(plain_size(now).1);
        }
        shade_window(app, window, &anim, now);
    } else if resized && !dock.is_maximized() {
        resize_window(window, &anim, now);
    }
}

#[tauri::command]
fn get_state(store: State<'_, ManagedStore>) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(guard.get_state())
}

#[tauri::command]
fn get_storage_info(store: State<'_, ManagedStore>) -> Result<StorageInfo, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(guard.get_storage_info())
}

#[tauri::command]
fn set_data_dir(
    app: tauri::AppHandle,
    window: WebviewWindow,
    store: State<'_, ManagedStore>,
    hotkey_mgr: State<'_, ManagedHotkey>,
    dir: String,
) -> Result<SwitchDirResult, String> {
    let (before, res) = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        (guard.settings().clone(), guard.switch_data_dir(&dir)?)
    };
    apply_settings_change(&app, &window, &before, &res.state.settings);
    hotkey_mgr.inner.load(&res.state.settings);
    label_tray(&app, &res.state.settings);
    Ok(res)
}

#[tauri::command]
fn reset_data_dir(
    app: tauri::AppHandle,
    window: WebviewWindow,
    store: State<'_, ManagedStore>,
    hotkey_mgr: State<'_, ManagedHotkey>,
) -> Result<SwitchDirResult, String> {
    let (before, res) = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        (guard.settings().clone(), guard.switch_data_dir("")?)
    };
    apply_settings_change(&app, &window, &before, &res.state.settings);
    hotkey_mgr.inner.load(&res.state.settings);
    label_tray(&app, &res.state.settings);
    Ok(res)
}

#[tauri::command]
async fn pick_data_dir(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
) -> Result<Option<String>, String> {
    let start_dir = {
        let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.current_dir().clone()
    };

    let (tx, rx) = std::sync::mpsc::channel();
    let mut builder = app.dialog().file().set_title("选择 TODOT 本地数据库存放目录");
    if start_dir.exists() {
        builder = builder.set_directory(start_dir);
    }
    builder.pick_folder(move |folder| {
        let picked = folder
            .and_then(|fp| fp.into_path().ok())
            .map(|p| p.display().to_string());
        let _ = tx.send(picked);
    });

    tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or(None))
        .await
        .map_err(|e| e.to_string())
}

fn open_dir_in_os(dir: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("打开访达失败: {}", e))?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("打开目录失败: {}", e))?;
    }
    Ok(())
}

/// 只放行能直接交给浏览器或邮件软件的地址：记事本里的链接是随手贴进来的，别让它带着别的东西跑起来
fn is_plain_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let known = ["https://", "http://", "mailto:"]
        .iter()
        .any(|p| lower.len() > p.len() && lower.starts_with(p));
    known
        && url.len() <= 2048
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '`' | '\\' | '^' | '|'))
}

#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    if !is_plain_link(&url) {
        return Err("只能打开 http、https 和 mailto 链接".to_string());
    }
    // Windows 上不走 cmd /C start：网址里的 & 会被它当成下一条命令
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = Command::new("xdg-open");
    cmd.arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开链接失败: {}", e))
}

#[tauri::command]
fn open_data_dir(store: State<'_, ManagedStore>) -> Result<(), String> {
    let dir = {
        let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.current_dir().clone()
    };
    open_dir_in_os(&dir)
}

#[tauri::command]
async fn backup_data_dir(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
) -> Result<Option<BackupResult>, String> {
    let start_dir = {
        let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard
            .current_dir()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| guard.current_dir().clone())
    };

    let (tx, rx) = std::sync::mpsc::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_title("选择 TODOT 备份存放目录（将自动创建带时间戳的备份文件夹）");
    if start_dir.exists() {
        builder = builder.set_directory(start_dir);
    }
    builder.pick_folder(move |folder| {
        let picked = folder.and_then(|fp| fp.into_path().ok());
        let _ = tx.send(picked);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or(None))
        .await
        .map_err(|e| e.to_string())?;

    let Some(dest_parent) = picked else {
        return Ok(None);
    };

    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    let res = guard.backup_data_dir(&dest_parent)?;
    Ok(Some(res))
}

#[tauri::command]
fn open_last_backup_dir(store: State<'_, ManagedStore>) -> Result<(), String> {
    let dir = {
        let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard
            .last_backup_dir()
            .cloned()
            .ok_or_else(|| "尚未执行备份".to_string())?
    };
    if !dir.exists() {
        return Err("备份目录已不存在".to_string());
    }
    open_dir_in_os(&dir)
}

#[tauri::command]
fn read_clipboard_attachments() -> Result<Vec<ClipboardStagedItem>, String> {
    clipboard::read_system_clipboard()
}

#[tauri::command]
fn open_attachment(
    store: State<'_, ManagedStore>,
    kind: String,
    file_name: String,
) -> Result<(), String> {
    let path = {
        let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.attachment_path(&kind, &file_name)?
    };

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("cmd")
            .args(["/C", "start", "", &path.display().to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("打开附件失败: {}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("打开附件失败: {}", e))?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("打开附件失败: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
fn add_item(
    store: State<'_, ManagedStore>,
    text: String,
    notes: Option<String>,
    due_at: String,
    attachments: Option<Vec<PendingAttachmentInput>>,
    important: Option<bool>,
    recurrence: Option<String>,
) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.add_item_with_attachments(
        text,
        notes.unwrap_or_default(),
        due_at,
        attachments.unwrap_or_default(),
        important.unwrap_or(false),
        recurrence.as_deref().unwrap_or(""),
    )
}

#[tauri::command]
fn add_attachments(
    store: State<'_, ManagedStore>,
    item_id: String,
    attachments: Vec<PendingAttachmentInput>,
) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.add_attachments_to_item(&item_id, attachments)
}

#[tauri::command]
fn remove_file(
    store: State<'_, ManagedStore>,
    item_id: String,
    file_id: String,
) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.remove_file(&item_id, &file_id)
}

#[tauri::command]
fn update_item(
    store: State<'_, ManagedStore>,
    id: String,
    patch: UpdateItemPatch,
    record_undo: bool,
) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.update_item(&id, patch, record_undo)
}

#[tauri::command]
fn toggle_done(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    id: String,
) -> Result<AppStateData, String> {
    let next = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.toggle_done(&id)?
    };
    dock::refresh_edge_mark(&app);
    Ok(next)
}

#[tauri::command]
fn complete_item_with_verify(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    id: String,
    verify_note: Option<String>,
    attachments: Option<Vec<PendingAttachmentInput>>,
) -> Result<AppStateData, String> {
    let next = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.complete_item_with_verify(
            &id,
            verify_note.unwrap_or_default(),
            attachments.unwrap_or_default(),
        )?
    };
    dock::refresh_edge_mark(&app);
    Ok(next)
}

#[tauri::command]
fn toggle_important(store: State<'_, ManagedStore>, id: String) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.toggle_important(&id)
}

#[tauri::command]
fn remove_item(store: State<'_, ManagedStore>, id: String) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.remove_item(&id)
}

#[tauri::command]
fn reorder_items(
    store: State<'_, ManagedStore>,
    dragged_id: String,
    target_id: String,
) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.reorder(&dragged_id, &target_id)
}

#[tauri::command]
fn remove_image(
    store: State<'_, ManagedStore>,
    item_id: String,
    image_id: String,
) -> Result<AppStateData, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.remove_image(&item_id, &image_id)
}

#[tauri::command]
fn read_image(
    store: State<'_, ManagedStore>,
    kind: String,
    file_name: String,
    mime: String,
) -> Result<String, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.read_image_data_url(&kind, &file_name, &mime)
}

#[tauri::command]
fn undo_action(store: State<'_, ManagedStore>) -> Result<Option<UndoResult>, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.undo()
}

#[tauri::command]
fn update_settings(
    app: tauri::AppHandle,
    window: WebviewWindow,
    dock: State<'_, ManagedDock>,
    patch: UpdateSettingsPatch,
) -> Result<AppStateData, String> {
    let dock_toggle = patch.edge_dock_enabled;
    let theme_changed = patch.theme.is_some();
    let next = change_settings(&app, &window, patch)?;

    if let Some(enabled) = dock_toggle {
        if !enabled {
            dock::expand_if_retracted(&app);
            dock::hide_edge_mark(&app);
            dock.set_enabled(false);
            dock::notify_frontend_dock(&window, DockEdge::None, false);
        } else {
            dock.set_enabled(true);
        }
    }

    if theme_changed {
        spotlight::sync_spotlight_theme(&app, &next.settings.theme, |w, t| {
            apply_spotlight_glass(w, t);
        });
        dock::refresh_edge_mark(&app);
    }

    Ok(next)
}

#[tauri::command]
fn toggle_maximize(
    app: tauri::AppHandle,
    window: WebviewWindow,
    dock: State<'_, ManagedDock>,
) -> bool {
    let fill = !dock.is_maximized();
    fill_screen(&app, &window, fill);
    fill
}

#[tauri::command]
fn start_drag(window: WebviewWindow, dock: State<'_, ManagedDock>) -> Result<(), String> {
    if dock.is_maximized() {
        return Ok(());
    }
    window.start_dragging().map_err(|e| e.to_string())
}

/// 全屏放大状态下拖动标题栏：参考 Windows 原生最大化拖窗，自动还原到缩小尺寸并定位到鼠标下无缝继续拖动
#[tauri::command]
fn drag_from_maximized(
    app: tauri::AppHandle,
    window: WebviewWindow,
    store: State<'_, ManagedStore>,
    anim: State<'_, WindowAnimState>,
    dock: State<'_, ManagedDock>,
    grab_ratio: f64,
    grab_offset_y: f64,
) -> Result<(), String> {
    if !dock.is_maximized() {
        return window.start_dragging().map_err(|e| e.to_string());
    }

    let settings = store
        .0
        .lock()
        .map_err(|_| "状态锁异常".to_string())?
        .settings()
        .clone();
    let shaded = settings.shaded;
    let ratio = grab_ratio.clamp(0.08, 0.92);
    let offset_y = grab_offset_y.clamp(8.0, 48.0);
    let plain = anim.plain.lock().ok().and_then(|mut g| g.take());
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let (def_w, def_h) = plain_size(&settings);

    anim.settle(if shaded { WIN_HEIGHT_SHADED } else { anim.tall() });
    anim.animating.store(true, Ordering::SeqCst);
    dock.set_maximized(false);
    let _ = window.set_min_size(Some(LogicalSize::new(
        300.0,
        if shaded { 88.0 } else { 320.0 },
    )));

    #[cfg(target_os = "windows")]
    {
        let (rw, rh_full) = plain
            .map(|(_, _, w, h)| (w.max(300), h.max(260)))
            .unwrap_or((
                (def_w * scale).round() as u32,
                (def_h * scale).round() as u32,
            ));
        let rh = if shaded {
            (WIN_HEIGHT_SHADED * scale).round() as u32
        } else {
            rh_full
        };
        let _ = window.set_size(tauri::PhysicalSize::new(rw, rh.max(88)));
        if let (Some((cx, cy)), Ok(hwnd)) = (win_acrylic::cursor_pos(), window.hwnd()) {
            let h = hwnd.0 as isize;
            let (dx, dy) = win_acrylic::client_frame_inset(h);
            let new_x = cx - dx - (f64::from(rw) * ratio).round() as i32;
            let new_y = cy - dy - (offset_y * scale).round() as i32;
            let _ = window.set_position(tauri::PhysicalPosition::new(new_x, new_y));
            apply_windows_no_taskbar(&window);
            if settings.translucent {
                apply_vibrancy_effect(&window, true, &settings.theme);
            }
            win_acrylic::set_corner_round(h, true);
        }
        let target_log_h = (f64::from(rh) / scale).round();
        if let Ok(mut g) = anim.current_height.lock() {
            *g = target_log_h;
        }
    }

    #[cfg(target_os = "macos")]
    {
        let (rw, rh_full) = plain
            .map(|f| (f.size.width.max(300.0), f.size.height.max(260.0)))
            .unwrap_or((def_w, def_h));
        let rh = if shaded { WIN_HEIGHT_SHADED } else { rh_full };
        screen::restore_under_cursor(&window, rw, rh, ratio, offset_y);
        if let Ok(mut g) = anim.current_height.lock() {
            *g = rh;
        }
        let _ = scale;
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (plain, ratio, offset_y, scale);
        let h = if shaded { WIN_HEIGHT_SHADED } else { def_h };
        let _ = window.set_size(LogicalSize::new(def_w, h));
    }

    anim.animating.store(false, Ordering::SeqCst);
    let _ = window.eval("window.__todotMaximizeState && window.__todotMaximizeState(false);");
    dock::hide_edge_mark(&app);
    dock.mark_user_moved();
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
fn begin_mark_drag(app: tauri::AppHandle) {
    #[cfg(target_os = "windows")]
    edge_win::begin_mark_drag(&app);
    #[cfg(not(target_os = "windows"))]
    let _ = app;
}

#[tauri::command]
fn start_resize(window: WebviewWindow, direction: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn ReleaseCapture() -> i32;
            fn PostMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        }
        const WM_SYSCOMMAND: u32 = 0x0112;
        const SC_SIZE: usize = 0xF000;
        let edge: usize = match direction.as_str() {
            "w" => 1,
            "e" => 2,
            "n" => 3,
            "nw" => 4,
            "ne" => 5,
            "s" => 6,
            "sw" => 7,
            "se" => 8,
            _ => return Err("无效缩放方向".to_string()),
        };
        if let Ok(hwnd) = window.hwnd() {
            unsafe {
                let _ = ReleaseCapture();
                let _ = PostMessageW(hwnd.0 as isize, WM_SYSCOMMAND, SC_SIZE | edge, 0);
            }
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, direction);
        Ok(())
    }
}

#[tauri::command]
fn reset_window_size(
    app: tauri::AppHandle,
    window: WebviewWindow,
    store: State<'_, ManagedStore>,
    anim: State<'_, WindowAnimState>,
) -> Result<AppStateData, String> {
    fill_screen(&app, &window, false);
    let patch = UpdateSettingsPatch {
        shaded: Some(false),
        window_width: Some(WIN_WIDTH_DEFAULT),
        window_height: Some(WIN_HEIGHT_DEFAULT),
        ..Default::default()
    };
    let next = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.update_settings(patch)?
    };
    resize_window(&window, &anim, &next.settings);
    Ok(next)
}

#[tauri::command]
fn set_dock_editing(dock: State<'_, ManagedDock>, editing: bool) {
    dock.set_editing(editing);
}

#[tauri::command]
fn set_dock_hover(dock: State<'_, ManagedDock>, hovered: bool) {
    dock.set_frontend_hovered(hovered);
}

#[tauri::command]
fn save_main_draft(store: State<'_, ManagedStore>, text: String) -> Result<(), String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.save_main_draft(&text);
    Ok(())
}

#[tauri::command]
fn set_hotkey_recording(hotkey_mgr: State<'_, ManagedHotkey>, recording: bool) {
    hotkey_mgr.recording.store(recording, Ordering::SeqCst);
}

#[tauri::command]
fn get_quick_draft(store: State<'_, ManagedStore>) -> Result<QuickDraft, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(guard.get_quick_draft())
}

#[tauri::command]
fn save_quick_draft(
    store: State<'_, ManagedStore>,
    text: String,
    due_at: String,
    important: bool,
    ignored: Option<Vec<String>>,
) -> Result<QuickDraft, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.save_quick_draft_fields(text, due_at, important, ignored.unwrap_or_default())
}

#[tauri::command]
fn add_quick_draft_attachments(
    store: State<'_, ManagedStore>,
    attachments: Vec<PendingAttachmentInput>,
) -> Result<QuickDraft, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.add_quick_draft_attachments(attachments)
}

#[tauri::command]
fn remove_quick_draft_attachment(
    store: State<'_, ManagedStore>,
    id: String,
) -> Result<QuickDraft, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.remove_quick_draft_attachment(&id)
}

#[tauri::command]
fn clear_quick_draft(store: State<'_, ManagedStore>) -> Result<QuickDraft, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.clear_quick_draft()
}

#[tauri::command]
async fn commit_quick_draft(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    text: String,
    notes: String,
    due_at: String,
    important: bool,
    recurrence: Option<String>,
) -> Result<AppStateData, String> {
    let next = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.commit_quick_draft(
            text,
            notes,
            due_at,
            important,
            recurrence.as_deref().unwrap_or(""),
        )?
    };
    push_state_to_main(&app, &next);
    spotlight::reset_spotlight_height(&app);
    spotlight::hide_spotlight_inner(&app, true);
    Ok(next)
}

#[tauri::command]
async fn hide_spotlight(app: tauri::AppHandle, restore_focus: bool) {
    spotlight::hide_spotlight_inner(&app, restore_focus);
}

#[tauri::command]
async fn resize_spotlight(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    height: f64,
) -> Result<(), String> {
    let theme = store
        .0
        .lock()
        .ok()
        .map(|mut g| g.get_state().settings.theme)
        .unwrap_or_else(|| "graphite".to_string());
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        spotlight::resize_spotlight_height(&app_handle, height, &theme, |w, t| {
            apply_spotlight_glass(w, t);
        });
    });
    Ok(())
}

#[tauri::command]
fn get_daily_export_text(
    store: State<'_, ManagedStore>,
    date: Option<String>,
) -> Result<String, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    Ok(guard.format_daily_export_text(date.as_deref().unwrap_or("")))
}

#[tauri::command]
fn get_review_analytics(
    store: State<'_, ManagedStore>,
    days: Option<u32>,
) -> Result<ReviewAnalytics, String> {
    let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.get_review_analytics(days.unwrap_or(7))
}

#[tauri::command]
async fn export_daily_text(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    date: Option<String>,
) -> Result<Option<String>, String> {
    let target_date = match date.as_deref().map(str::trim) {
        Some(s) if s.len() >= 10 => s[..10].to_string(),
        _ => chrono::Local::now().format("%Y-%m-%d").to_string(),
    };
    let (content, default_dir) = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        let txt = guard.format_daily_export_text(&target_date);
        let dir = dirs::desktop_dir().unwrap_or_else(|| guard.current_dir().clone());
        (txt, dir)
    };

    let file_name = format!("TODOT-{}.txt", target_date);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_title("导出每日待办清单")
        .set_file_name(&file_name)
        .add_filter("文本文件 (*.txt)", &["txt"])
        .add_filter("Markdown (*.md)", &["md"]);
    if default_dir.exists() {
        builder = builder.set_directory(default_dir);
    }
    builder.save_file(move |fp| {
        let path = fp.and_then(|p| p.into_path().ok());
        let _ = tx.send(path);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or(None))
        .await
        .map_err(|e| e.to_string())?;

    if let Some(path) = picked {
        std::fs::write(&path, content.as_bytes())
            .map_err(|e| format!("写入导出文件失败: {}", e))?;
        return Ok(Some(path.display().to_string()));
    }
    Ok(None)
}

#[tauri::command]
fn get_tag_notes(store: State<'_, ManagedStore>) -> Result<TagNotesPayload, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.get_tag_notes()
}

#[tauri::command]
fn set_active_tag_note(store: State<'_, ManagedStore>, id: String) -> Result<(), String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.set_active_tag_note(&id)
}

#[tauri::command]
fn create_tag_note(
    store: State<'_, ManagedStore>,
    name: String,
) -> Result<TagNotesPayload, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.create_tag_note(name)
}

#[tauri::command]
fn update_tag_note_content(
    store: State<'_, ManagedStore>,
    id: String,
    content: String,
    images: Option<Vec<NoteImagePlace>>,
) -> Result<String, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.update_tag_note(&id, content, images)
}

#[tauri::command]
async fn add_note_image(
    store: State<'_, ManagedStore>,
    note_id: String,
    image: PendingAttachmentInput,
) -> Result<NoteImage, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.add_note_image(&note_id, &image)
}

#[tauri::command]
fn adopt_note_image(
    store: State<'_, ManagedStore>,
    note_id: String,
    file_name: String,
) -> Result<Option<NoteImage>, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.adopt_note_image(&note_id, &file_name)
}

#[tauri::command]
fn rename_tag_note(
    store: State<'_, ManagedStore>,
    id: String,
    name: String,
) -> Result<TagNotesPayload, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.rename_tag_note(&id, name)
}

#[tauri::command]
fn delete_tag_note(
    store: State<'_, ManagedStore>,
    id: String,
) -> Result<TagNotesPayload, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.delete_tag_note(&id)
}

#[tauri::command]
fn restore_tag_note(
    store: State<'_, ManagedStore>,
    id: String,
) -> Result<TagNotesPayload, String> {
    let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.restore_tag_note(&id)
}

#[tauri::command]
async fn export_tag_note_text(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    id: String,
    // 界面排好的正文：图已经按位置写成链接了
    content: String,
) -> Result<Option<String>, String> {
    let (note, default_dir) = {
        let guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        let n = guard
            .get_tag_note_by_id(&id)
            .ok_or_else(|| "未找到该标签记事".to_string())?;
        let dir = dirs::desktop_dir().unwrap_or_else(|| guard.current_dir().clone());
        (n, dir)
    };

    let safe_name: String = note
        .name
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let file_name = format!("TODOT-{}.txt", if safe_name.is_empty() { "记事" } else { &safe_name });
    let header = format!(
        "# {}\n更新于：{}\n========================================\n\n{}",
        note.name,
        note.updated_at.replace('T', " "),
        content
    );

    let (tx, rx) = std::sync::mpsc::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_title("导出标签记事")
        .set_file_name(&file_name)
        .add_filter("文本文件 (*.txt)", &["txt"])
        .add_filter("Markdown (*.md)", &["md"]);
    if default_dir.exists() {
        builder = builder.set_directory(default_dir);
    }
    builder.save_file(move |fp| {
        let path = fp.and_then(|p| p.into_path().ok());
        let _ = tx.send(path);
    });

    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or(None))
        .await
        .map_err(|e| e.to_string())?;

    if let Some(path) = picked {
        std::fs::write(&path, header.as_bytes())
            .map_err(|e| format!("写入导出文件失败: {}", e))?;
        return Ok(Some(path.display().to_string()));
    }
    Ok(None)
}

#[tauri::command]
fn get_autostart_status() -> bool {
    autostart::is_enabled()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    autostart::set_enabled(enabled)
}

#[tauri::command]
async fn open_spotlight(app: tauri::AppHandle) {
    trigger_spotlight(&app);
}

#[tauri::command]
fn hide_to_tray(app: tauri::AppHandle, window: WebviewWindow) -> Result<(), String> {
    if let Some(dock) = app.try_state::<ManagedDock>() {
        if let Ok(mut g) = dock.inner.lock() {
            g.retracted = false;
            g.outside_since = None;
        }
    }
    dock::hide_edge_mark(&app);
    window.hide().map_err(|e| e.to_string())
}

fn window_hwnd(window: &WebviewWindow) -> isize {
    #[cfg(target_os = "windows")]
    {
        window.hwnd().map(|h| h.0 as isize).unwrap_or(0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        0
    }
}

#[tauri::command]
fn get_hotkey_status(hotkey_mgr: State<'_, ManagedHotkey>) -> HotkeyStatuses {
    hotkey_mgr.inner.status()
}

#[tauri::command]
fn set_global_hotkey(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    hotkey_mgr: State<'_, ManagedHotkey>,
    slot: HotkeySlot,
    enabled: bool,
    shortcut: String,
) -> Result<HotkeyUpdateResult, String> {
    let st = hotkey_mgr.inner.apply(slot, enabled, &shortcut)?;
    let (enabled, shortcut) = (Some(st.enabled), Some(st.shortcut));
    let patch = match slot {
        HotkeySlot::QuickAdd => UpdateSettingsPatch {
            hotkey_enabled: enabled,
            quick_add_hotkey: shortcut,
            ..Default::default()
        },
        HotkeySlot::Summon => UpdateSettingsPatch {
            summon_enabled: enabled,
            summon_hotkey: shortcut,
            ..Default::default()
        },
    };
    let state = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.update_settings(patch)?
    };
    label_tray(&app, &state.settings);
    Ok(HotkeyUpdateResult {
        state,
        hotkeys: hotkey_mgr.inner.status(),
    })
}

/// 托盘菜单里写着快捷键的那两项
struct TrayLabels {
    quick_add: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
}

fn tray_texts(s: &AppSettings) -> (String, String) {
    let with_key = |name: &str, enabled: bool, key: &str| {
        if enabled {
            format!("{name} ({})", hotkey::shown(key))
        } else {
            name.to_string()
        }
    };
    (
        with_key("中心快速输入", s.hotkey_enabled, &s.quick_add_hotkey),
        with_key("显示 / 隐藏主清单", s.summon_enabled, &s.summon_hotkey),
    )
}

fn label_tray(app: &tauri::AppHandle, settings: &AppSettings) {
    if let Some(labels) = app.try_state::<TrayLabels>() {
        let (quick_add, toggle) = tray_texts(settings);
        let _ = labels.quick_add.set_text(quick_add);
        let _ = labels.toggle.set_text(toggle);
    }
}

#[tauri::command]
fn finish_quick_add(
    app: tauri::AppHandle,
    window: WebviewWindow,
    hotkey_mgr: State<'_, ManagedHotkey>,
    restore_window: bool,
) -> Result<Option<AppStateData>, String> {
    let (was_active, was_hidden, was_shaded, prev_hwnd) = {
        let mut sess = hotkey_mgr
            .session
            .lock()
            .map_err(|_| "快捷键会话锁异常".to_string())?;
        let tuple = (sess.active, sess.was_hidden, sess.was_shaded, sess.prev_hwnd);
        sess.active = false;
        sess.was_hidden = false;
        sess.was_shaded = false;
        sess.prev_hwnd = 0;
        tuple
    };

    if !was_active || !restore_window {
        return Ok(None);
    }

    let next_state = was_shaded
        .then(|| change_settings(&app, &window, shade_patch(true)).ok())
        .flatten();

    if was_hidden {
        let _ = window.hide();
    }

    hotkey::restore_foreground_hwnd(prev_hwnd, window_hwnd(&window));
    Ok(next_state)
}

/// 按下了全局快捷键
fn on_global_hotkey(app: &tauri::AppHandle, slot: HotkeySlot) {
    // 正在设置页录新组合：系统先截走了这一下，网页收不到，替它说一声，别去开窗
    if let Some(hk) = app.try_state::<ManagedHotkey>() {
        if hk.recording.load(Ordering::SeqCst) {
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.eval(&format!(
                    "window.__todotHotkeyPressed && window.__todotHotkeyPressed('{}');",
                    slot.id()
                ));
            }
            return;
        }
    }
    // 正看着大图：先收了它，焦点回到打开它的那扇窗
    if viewer::is_open(app) {
        let popup_open = app
            .get_webview_window(QUICK_ADD_WINDOW_LABEL)
            .is_some_and(|w| w.is_visible().unwrap_or(false));
        viewer::close(app, false);
        if slot == HotkeySlot::Summon || popup_open {
            return;
        }
    }
    match slot {
        HotkeySlot::QuickAdd => trigger_spotlight(app),
        HotkeySlot::Summon => toggle_summon(app),
    }
}

/// 唤出清单；它已经在最前面，就还成唤出之前的样子，键盘交回原来的软件
fn toggle_summon(app: &tauri::AppHandle) {
    let foreground = hotkey::get_foreground_hwnd();
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let (Some(win), Some(dock), Some(hk), Some(store)) = (
            app.get_webview_window("main"),
            app.try_state::<ManagedDock>(),
            app.try_state::<ManagedHotkey>(),
            app.try_state::<ManagedStore>(),
        ) else {
            return;
        };
        let set_shaded = |shaded: bool| {
            if let Ok(next) = change_settings(&app, &win, shade_patch(shaded)) {
                push_state_to_main(&app, &next);
            }
        };

        let shaded = store
            .0
            .lock()
            .map(|mut g| g.get_state().settings.shaded)
            .unwrap_or(false);
        let visible = win.is_visible().unwrap_or(false)
            && !win.is_minimized().unwrap_or(false)
            && !dock.is_retracted();

        if visible && !shaded && win.is_focused().unwrap_or(false) {
            let was = hk
                .summon
                .lock()
                .map(|mut g| std::mem::take(&mut *g))
                .unwrap_or_default();
            if was.was_shaded {
                set_shaded(true);
            }
            // 原来就摊在桌面上收成一条的，留在原处；别的收回屏边或藏起来
            if !(was.was_shaded && was.was_visible) && !dock::tuck(&app) {
                let _ = win.hide();
            }
            let back = match was.prev_hwnd {
                0 => hotkey::window_behind(),
                prev => prev,
            };
            hotkey::restore_foreground_hwnd(back, window_hwnd(&win));
            return;
        }

        let popup = app
            .get_webview_window(QUICK_ADD_WINDOW_LABEL)
            .map(|w| window_hwnd(&w))
            .unwrap_or(0);
        if let Ok(mut g) = hk.summon.lock() {
            *g = SummonSession {
                prev_hwnd: if foreground == popup { 0 } else { foreground },
                was_visible: visible,
                was_shaded: shaded,
            };
        }
        if shaded {
            set_shaded(false);
        }
        if dock.is_retracted() {
            dock::expand_if_retracted(&app);
            dock::hold_open(&app);
        } else {
            dock::hold_open(&app);
            show_main_focused(&win);
        }
        let _ = win.eval("window.__todotSummoned && window.__todotSummoned();");
    });
}

fn trigger_spotlight(app: &tauri::AppHandle) {
    let theme = app
        .try_state::<ManagedStore>()
        .and_then(|s| s.0.lock().ok().map(|mut g| g.get_state().settings.theme))
        .unwrap_or_else(|| "graphite".to_string());

    spotlight::toggle_spotlight(app, theme, |w, t| {
        apply_spotlight_glass(w, t);
    });
}

#[allow(dead_code)]
fn trigger_quick_add(app: &tauri::AppHandle) {
    let prev_hwnd = hotkey::get_foreground_hwnd();
    let app_for_main = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(win) = app_for_main.get_webview_window("main") else {
            return;
        };
        let self_hwnd = window_hwnd(&win);
        let is_visible = win.is_visible().unwrap_or(false);
        let is_focused = win.is_focused().unwrap_or(false);

        let was_shaded = is_shaded(&app_for_main);
        let updated_state_json = was_shaded
            .then(|| change_settings(&app_for_main, &win, shade_patch(false)).ok())
            .flatten()
            .and_then(|next| serde_json::to_string(&next).ok());

        let already_focused = is_visible && is_focused && !was_shaded;

        if !already_focused {
            if let Some(hk) = app_for_main.try_state::<ManagedHotkey>() {
                if let Ok(mut sess) = hk.session.lock() {
                    sess.active = true;
                    sess.was_hidden = !is_visible;
                    sess.was_shaded = was_shaded;
                    if prev_hwnd != 0 && prev_hwnd != self_hwnd {
                        sess.prev_hwnd = prev_hwnd;
                    }
                }
            }
            let _ = win.show();
            let _ = win.unminimize();
            hotkey::force_foreground_hwnd(self_hwnd);
            let _ = win.set_focus();
        }

        let js = if let Some(state_json) = updated_state_json {
            format!(
                "window.__todotQuickAdd && window.__todotQuickAdd({{ alreadyFocused: {}, state: {} }});",
                already_focused, state_json
            )
        } else {
            format!(
                "window.__todotQuickAdd && window.__todotQuickAdd({{ alreadyFocused: {} }});",
                already_focused
            )
        };
        let _ = win.eval(&js);
    });
}

fn is_shaded(app: &tauri::AppHandle) -> bool {
    app.state::<ManagedStore>()
        .0
        .lock()
        .map(|g| g.settings().shaded)
        .unwrap_or(false)
}

fn push_state_to_main(app: &tauri::AppHandle, next: &AppStateData) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(json) = serde_json::to_string(next) {
            let js = format!("window.__todotSyncState && window.__todotSyncState({});", json);
            let _ = win.eval(&js);
        }
    }
    dock::refresh_edge_mark(app);
}

#[tauri::command]
async fn open_image_viewer(window: WebviewWindow, image: ViewerImage) {
    viewer::open(&window, image);
}

#[tauri::command]
fn get_viewer_image(viewer: State<'_, ManagedViewer>, store: State<'_, ManagedStore>) -> Option<serde_json::Value> {
    let image = viewer.image()?;
    let theme = store.0.lock().map(|g| g.settings().theme.clone()).ok()?;
    Some(serde_json::json!({ "image": image, "theme": theme }))
}

#[tauri::command]
async fn close_image_viewer(app: tauri::AppHandle, remove: bool) {
    viewer::close(&app, remove);
}

#[tauri::command]
fn get_alert_payload(alert_mgr: State<'_, ManagedAlert>) -> Option<AlertPayload> {
    alert_mgr
        .runtime
        .lock()
        .ok()
        .and_then(|rt| rt.current_payload.clone())
}

#[tauri::command]
async fn dismiss_alert_overlay(app: tauri::AppHandle) {
    alert::close_alert_overlay(&app, true);
}

#[tauri::command]
async fn alert_complete_item(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    alert_mgr: State<'_, ManagedAlert>,
    id: String,
) -> Result<Option<AlertPayload>, String> {
    let is_preview = alert_mgr
        .runtime
        .lock()
        .ok()
        .and_then(|rt| rt.current_payload.as_ref().map(|p| p.preview))
        .unwrap_or(false);

    if !is_preview {
        let next = {
            let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.toggle_done(&id)?
        };
        push_state_to_main(&app, &next);
    }

    let remaining = {
        let mut rt = alert_mgr
            .runtime
            .lock()
            .map_err(|_| "警告状态锁异常".to_string())?;
        if let Some(ref mut p) = rt.current_payload {
            p.items.retain(|it| it.id != id);
            if p.items.is_empty() {
                None
            } else {
                Some(p.clone())
            }
        } else {
            None
        }
    };

    if remaining.is_none() {
        alert::close_alert_overlay(&app, true);
    }
    Ok(remaining)
}

#[tauri::command]
async fn alert_snooze_item(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
    alert_mgr: State<'_, ManagedAlert>,
    id: String,
    minutes: i64,
) -> Result<Option<AlertPayload>, String> {
    let is_preview = alert_mgr
        .runtime
        .lock()
        .ok()
        .and_then(|rt| rt.current_payload.as_ref().map(|p| p.preview))
        .unwrap_or(false);

    if !is_preview {
        let next = {
            let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.snooze_item(&id, minutes.max(1))?
        };
        push_state_to_main(&app, &next);
    }

    let remaining = {
        let mut rt = alert_mgr
            .runtime
            .lock()
            .map_err(|_| "警告状态锁异常".to_string())?;
        if let Some(ref mut p) = rt.current_payload {
            p.items.retain(|it| it.id != id);
            if p.items.is_empty() {
                None
            } else {
                Some(p.clone())
            }
        } else {
            None
        }
    };

    if remaining.is_none() {
        alert::close_alert_overlay(&app, true);
    }
    Ok(remaining)
}

#[tauri::command]
async fn alert_open_item(app: tauri::AppHandle, id: String) -> Result<(), String> {
    alert::close_alert_overlay(&app, false);
    dock::expand_if_retracted(&app);
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_handle.get_webview_window("main") {
            // 若主窗口处于收起态，自动展开以展示明细
            if is_shaded(&app_handle) {
                if let Ok(next) = change_settings(&app_handle, &win, shade_patch(false)) {
                    push_state_to_main(&app_handle, &next);
                }
            }
            show_main_focused(&win);
            if let Ok(id_json) = serde_json::to_string(&id) {
                let js = format!("window.__todotOpenItem && window.__todotOpenItem({});", id_json);
                let _ = win.eval(&js);
            }
        }
    });
    Ok(())
}

#[tauri::command]
async fn preview_overdue_alert(
    app: tauri::AppHandle,
    store: State<'_, ManagedStore>,
) -> Result<(), String> {
    let (sound, demo_item) = {
        let mut guard = store.0.lock().map_err(|_| "状态锁异常".to_string())?;
        let st = guard.get_state();
        let now_str = chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string();
        let candidate = st
            .items
            .iter()
            .find(|i| !i.done)
            .map(|i| AlertTaskItem {
                id: i.id.clone(),
                text: i.text.clone(),
                due_at: if i.due_at.is_empty() {
                    now_str.clone()
                } else {
                    i.due_at.clone()
                },
                notes: i.notes.clone(),
                important: i.important,
            })
            .unwrap_or(AlertTaskItem {
                id: "preview-demo".to_string(),
                text: "示例目标：阶段评审文档归档与同步".to_string(),
                due_at: now_str,
                notes: "只是给你看看样子，按 Esc 或点哪个按钮都能关掉。".to_string(),
                important: true,
            });
        (st.settings.overdue_alert_sound, candidate)
    };

    alert::show_alert_overlay(
        &app,
        AlertPayload {
            preview: true,
            sound,
            items: vec![demo_item],
        },
    );
    Ok(())
}

fn spawn_overdue_watcher(app: tauri::AppHandle) {
    thread::spawn(move || {
        // 启动后留 4 秒缓冲，避免冷启动瞬间弹窗
        thread::sleep(Duration::from_secs(4));
        loop {
            let check_result = (|| -> Option<AlertPayload> {
                let store = app.try_state::<ManagedStore>()?;
                let alert_mgr = app.try_state::<ManagedAlert>()?;

                let (enabled, sound, items) = {
                    let mut guard = store.0.lock().ok()?;
                    let st = guard.get_state();
                    (
                        st.settings.overdue_alert_enabled,
                        st.settings.overdue_alert_sound,
                        st.items,
                    )
                };
                if !enabled {
                    return None;
                }

                let now = chrono::Local::now().naive_local();
                let mut rt = alert_mgr.runtime.lock().ok()?;
                let newly = alert::collect_newly_overdue(&items, now, &mut rt.triggered);
                if newly.is_empty() {
                    return None;
                }

                // 若当前已打开非预览警告窗，合并新增到期项一起展示
                let mut merged = match rt.current_payload.as_ref() {
                    Some(existing) if !existing.preview => existing.items.clone(),
                    _ => Vec::new(),
                };
                for item in newly {
                    if !merged.iter().any(|x| x.id == item.id) {
                        merged.push(item);
                    }
                }
                Some(AlertPayload {
                    preview: false,
                    sound,
                    items: merged,
                })
            })();

            if let Some(payload) = check_result {
                alert::show_alert_overlay(&app, payload);
            }

            thread::sleep(Duration::from_secs(5));
        }
    });
}

fn toggle_window_visibility(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let is_visible = win.is_visible().unwrap_or(true);
        if is_visible {
            if let Some(dock) = app.try_state::<ManagedDock>() {
                if let Ok(mut g) = dock.inner.lock() {
                    g.retracted = false;
                    g.outside_since = None;
                }
            }
            dock::hide_edge_mark(app);
            let _ = win.hide();
        } else {
            let was_retracted = app
                .try_state::<ManagedDock>()
                .map(|d| d.is_retracted())
                .unwrap_or(false);
            if was_retracted {
                dock::expand_if_retracted(app);
            } else {
                show_main_focused(&win);
            }
        }
    }
}

/// 开机时把窗口放回上次的地方；那块屏不在了就留在默认位置
fn restore_window_pos(win: &WebviewWindow, s: &AppSettings) {
    let (Some(x), Some(y)) = (s.window_x, s.window_y) else {
        return;
    };
    #[cfg(target_os = "macos")]
    screen::put_top_left(win, f64::from(x), f64::from(y), s.window_points);
    #[cfg(not(target_os = "macos"))]
    if is_position_on_any_monitor(win, x, y) {
        let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

#[cfg(not(target_os = "macos"))]
fn is_position_on_any_monitor(window: &WebviewWindow, x: i32, y: i32) -> bool {
    if let Ok(monitors) = window.available_monitors() {
        for m in monitors {
            let pos = m.position();
            let size = m.size();
            let min_x = pos.x - 100;
            let max_x = pos.x + size.width as i32 - 80;
            let min_y = pos.y - 40;
            let max_y = pos.y + size.height as i32 - 60;
            if x >= min_x && x <= max_x && y >= min_y && y <= max_y {
                return true;
            }
        }
    }
    false
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // P0 基线：先获取跨平台单实例锁，二次启动直接唤醒已有窗口并安全退出，绝不触碰数据库或热键
    let Some(single_instance) = instance::acquire_single_instance() else {
        return;
    };
    autostart::sync_path_if_enabled();

    let mut storage = TodoStorage::init().expect("初始化 TODOT 本地 SQLite 数据库失败");
    let initial_state = storage.get_state();
    let initial_settings = initial_state.settings.clone();
    let anim_state = WindowAnimState::new(&initial_settings);
    let alert_state = ManagedAlert::new(&initial_state.items);
    let dock_state = ManagedDock::new(
        initial_settings.edge_dock_enabled,
        &initial_settings.dock_edge,
    );
    let spotlight_state = ManagedSpotlight::default();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(ManagedStore(Mutex::new(storage)))
        .manage(anim_state)
        .manage(alert_state)
        .manage(ManagedViewer::default())
        .manage(dock_state)
        .manage(spotlight_state);
    #[cfg(target_os = "macos")]
    let builder = builder.manage(edge::ManagedEdge::at(initial_settings.dock_along));
    #[cfg(target_os = "windows")]
    let builder = builder.manage(edge_win::ManagedEdge::at(initial_settings.dock_along));

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut app = builder
        .setup(move |app| {
            let app_for_activate = app.handle().clone();
            single_instance.listen_activations(move || {
                let h = app_for_activate.clone();
                let _ = app_for_activate.run_on_main_thread(move || {
                    let was_retracted = h
                        .try_state::<ManagedDock>()
                        .map(|d| d.is_retracted())
                        .unwrap_or(false);
                    if was_retracted {
                        dock::expand_if_retracted(&h);
                    } else if let Some(win) = h.get_webview_window("main") {
                        show_main_focused(&win);
                    }
                });
            });
            app.manage(single_instance);

            if let Some(win) = app.get_webview_window("main") {
                apply_windows_no_taskbar(&win);
                #[cfg(target_os = "macos")]
                {
                    screen::follow_spaces(&win);
                    let _ = app.handle().set_activation_policy(tauri::ActivationPolicy::Regular);
                }
                let anim = app.state::<WindowAnimState>();
                pin_window(&win, initial_settings.always_on_top);
                resize_window(&win, &anim, &initial_settings);
                apply_vibrancy_effect(&win, initial_settings.translucent, &initial_settings.theme);

                restore_window_pos(&win, &initial_settings);
            }

            let app_handle_hk = app.handle().clone();
            let hk_mgr = HotkeyManager::start(move |slot| on_global_hotkey(&app_handle_hk, slot));
            hk_mgr.load(&initial_settings);
            app.manage(ManagedHotkey {
                inner: hk_mgr,
                session: Mutex::new(QuickAddSession::default()),
                summon: Mutex::new(SummonSession::default()),
                recording: AtomicBool::new(false),
            });

            spawn_overdue_watcher(app.handle().clone());

            let app_for_dock = app.handle().clone();
            dock::spawn_dock_watcher(app.handle().clone(), move |edge, along: Option<f64>, x, y| {
                if let Some(store) = app_for_dock.try_state::<ManagedStore>() {
                    if let Ok(mut guard) = store.0.lock() {
                        guard.save_dock_edge(edge.as_str());
                        if let Some(along) = along {
                            guard.save_dock_along(along);
                        }
                        guard.save_window_pos(x, y);
                    }
                }
            });

            let (quick_add_text, toggle_text) = tray_texts(&initial_settings);
            let item_quick_add =
                MenuItem::with_id(app, "quick_add", quick_add_text, true, None::<&str>)?;
            let item_toggle = MenuItem::with_id(app, "toggle", toggle_text, true, None::<&str>)?;
            app.manage(TrayLabels {
                quick_add: item_quick_add.clone(),
                toggle: item_toggle.clone(),
            });
            let item_center =
                MenuItem::with_id(app, "center", "居中并解除吸附", true, None::<&str>)?;
            let item_quit = MenuItem::with_id(app, "quit", "退出 TODOT", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&item_quick_add, &item_toggle, &item_center, &item_quit],
            )?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("TODOT — 桌面清单")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quick_add" => trigger_spotlight(app),
                    "toggle" => toggle_window_visibility(app),
                    "center" => {
                        if let Some(win) = app.get_webview_window("main") {
                            fill_screen(app, &win, false);
                        }
                        if let Some(dock) = app.try_state::<ManagedDock>() {
                            dock.clear_dock();
                        }
                        dock::hide_edge_mark(app);
                        if let Some(store) = app.try_state::<ManagedStore>() {
                            if let Ok(mut guard) = store.0.lock() {
                                guard.save_dock_edge("none");
                            }
                        }
                        if let Some(win) = app.get_webview_window("main") {
                            dock::notify_frontend_dock(&win, DockEdge::None, false);
                            let _ = win.center();
                            show_main_focused(&win);
                        }
                    }
                    "quit" => {
                        if let Some(store) = app.try_state::<ManagedStore>() {
                            if let Ok(guard) = store.0.lock() {
                                guard.checkpoint_and_flush();
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_window_visibility(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| match event {
            #[cfg_attr(target_os = "macos", allow(unused_variables))]
            WindowEvent::Moved(pos) => {
                if window.label() == "main" {
                    let ours = window
                        .try_state::<ManagedDock>()
                        .is_some_and(|d| d.is_programmatic_move() || d.is_maximized());
                    if !ours {
                        if let Some(dock) = window.try_state::<ManagedDock>() {
                            dock.mark_user_moved();
                        }
                        #[cfg(target_os = "macos")]
                        let at = window
                            .get_webview_window("main")
                            .and_then(|w| screen::top_left(&w));
                        #[cfg(not(target_os = "macos"))]
                        let at = Some((pos.x, pos.y));
                        if let (Some((x, y)), Some(store)) =
                            (at, window.try_state::<ManagedStore>())
                        {
                            if let Ok(mut guard) = store.0.lock() {
                                guard.save_window_pos(x, y);
                            }
                        }
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if window.label() == "main" && size.width > 0 && size.height > 0 {
                    let app = window.app_handle();
                    let (Some(anim), Some(dock), Some(store), Some(win)) = (
                        app.try_state::<WindowAnimState>(),
                        app.try_state::<ManagedDock>(),
                        app.try_state::<ManagedStore>(),
                        app.get_webview_window("main"),
                    ) else {
                        return;
                    };
                    if anim.animating.load(Ordering::SeqCst)
                        || dock.animating.load(Ordering::SeqCst)
                    {
                        return;
                    }
                    let Ok(settings) = store.0.lock().map(|g| g.settings().clone()) else {
                        return;
                    };
                    if settings.shaded {
                        return;
                    }
                    #[cfg(target_os = "windows")]
                    let held = hold_glass(&win, settings.translucent, &settings.theme);
                    #[cfg(not(target_os = "windows"))]
                    let held = false;
                    if settings.translucent
                        && !held
                        && !anim.applying_vibrancy.swap(true, Ordering::SeqCst)
                    {
                        apply_vibrancy_effect(&win, true, &settings.theme);
                        anim.applying_vibrancy.store(false, Ordering::SeqCst);
                    }
                    let scale = window.scale_factor().unwrap_or(1.0);
                    let lw = (size.width as f64 / scale).round();
                    let lh = (size.height as f64 / scale).round();
                    // 铺满是一时的，记住的始终是平时的大小
                    if dock.is_maximized() || lw < 295.0 || lh < 260.0 {
                        return;
                    }
                    anim.set_tall(lh);
                    if let Ok(mut g) = anim.current_height.lock() {
                        *g = lh;
                    }
                    // 拖着的时候不步步写库，松手一起记
                    if !held {
                        keep_window_size(&win, lw, lh);
                    }
                    let _ = win.eval(&format!(
                        "window.__todotWinSize && window.__todotWinSize({}, {});",
                        lw as i32, lh as i32
                    ));
                }
            }
            WindowEvent::Focused(false) => {
                if window.label() == QUICK_ADD_WINDOW_LABEL {
                    spotlight::hide_spotlight_on_blur(window.app_handle());
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "main" {
                    api.prevent_close();
                    if let Some(dock) = window.try_state::<ManagedDock>() {
                        if let Ok(mut g) = dock.inner.lock() {
                            g.retracted = false;
                            g.outside_since = None;
                        }
                    }
                    dock::hide_edge_mark(window.app_handle());
                    let _ = window.hide();
                } else if window.label() == QUICK_ADD_WINDOW_LABEL {
                    api.prevent_close();
                    spotlight::hide_spotlight_inner(window.app_handle(), false);
                } else if window.label() == "edge-mark" {
                    api.prevent_close();
                } else if window.label() == ALERT_WINDOW_LABEL {
                    // 隐藏并复用全屏提醒窗，绝不反复销毁重建 WebView2，且确保立刻点击穿透
                    api.prevent_close();
                    alert::close_alert_overlay(window.app_handle(), false);
                } else if window.label() == VIEWER_WINDOW_LABEL {
                    api.prevent_close();
                    viewer::close(window.app_handle(), false);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_storage_info,
            set_data_dir,
            reset_data_dir,
            pick_data_dir,
            open_data_dir,
            open_link,
            backup_data_dir,
            open_last_backup_dir,
            read_clipboard_attachments,
            open_attachment,
            add_item,
            add_attachments,
            update_item,
            toggle_done,
            complete_item_with_verify,
            toggle_important,
            remove_item,
            reorder_items,
            remove_image,
            remove_file,
            read_image,
            undo_action,
            update_settings,
            get_hotkey_status,
            set_global_hotkey,
            set_hotkey_recording,
            finish_quick_add,
            get_alert_payload,
            dismiss_alert_overlay,
            alert_complete_item,
            alert_snooze_item,
            alert_open_item,
            preview_overdue_alert,
            open_image_viewer,
            get_viewer_image,
            close_image_viewer,
            start_drag,
            drag_from_maximized,
            begin_mark_drag,
            start_resize,
            toggle_maximize,
            reset_window_size,
            set_dock_editing,
            set_dock_hover,
            save_main_draft,
            get_quick_draft,
            save_quick_draft,
            add_quick_draft_attachments,
            remove_quick_draft_attachment,
            clear_quick_draft,
            commit_quick_draft,
            hide_spotlight,
            resize_spotlight,
            open_spotlight,
            get_autostart_status,
            set_autostart,
            get_daily_export_text,
            get_review_analytics,
            export_daily_text,
            get_tag_notes,
            set_active_tag_note,
            create_tag_note,
            update_tag_note_content,
            add_note_image,
            adopt_note_image,
            rename_tag_note,
            delete_tag_note,
            restore_tag_note,
            export_tag_note_text,
            hide_to_tray,
        ])
        .build(tauri::generate_context!())
        .expect("启动 TODOT 桌面程序失败");

    // 主窗口得在“小工具”身份下建出来，才能浮在别的软件的全屏桌面上（见 screen::build_floating）；
    // 它在 setup 之前就建好了，所以从启动起就换上，setup 里再转回普通软件
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    app.run(|app_handle, event| match event {
        RunEvent::Exit => {
            if let Some(store) = app_handle.try_state::<ManagedStore>() {
                if let Ok(guard) = store.0.lock() {
                    guard.checkpoint_and_flush();
                }
            }
        }
        // 点程序坞图标：收进屏边或菜单栏的清单重新出来
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            dock::expand_if_retracted(app_handle);
            if let Some(win) = app_handle.get_webview_window("main") {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::is_plain_link;

    #[test]
    fn only_plain_web_and_mail_links_open() {
        for ok in [
            "https://example.com/a?b=1&c=2#d",
            "HTTP://example.com",
            "https://例子.中国/路径",
            "mailto:a@example.com",
        ] {
            assert!(is_plain_link(ok), "{ok}");
        }
        for bad in [
            "",
            "https://",
            "example.com",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "/Applications/Calculator.app",
            "-a Calculator",
            "https://a.com\" & calc",
            "https://a.com calc",
            "https://a.com\ncalc",
            "https://a.com|calc",
        ] {
            assert!(!is_plain_link(bad), "{bad}");
        }
        assert!(!is_plain_link(&format!("https://a.com/{}", "x".repeat(2048))));
    }
}
