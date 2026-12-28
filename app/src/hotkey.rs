//! 跨平台原生全局快捷键管理（零额外第三方 crate 依赖）
//! - Windows: 使用独立消息线程 + Win32 RegisterHotKey / UnregisterHotKey，0% CPU 空闲阻塞，
//!            并支持切回原前台窗口（用于快速输入后按 Esc 无缝返回原软件）
//! - macOS:   使用 Carbon RegisterEventHotKey 挂接主应用事件循环（无需辅助功能权限）

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use serde::Deserialize;

use crate::models::{AppSettings, HotkeyStatus, HotkeyStatuses};

/// 全局快捷键一共两个，各有各的组合和开关
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeySlot {
    /// 屏幕中央弹出输入框
    QuickAdd,
    /// 唤出 / 收起清单
    Summon,
}

impl HotkeySlot {
    pub const ALL: [HotkeySlot; 2] = [HotkeySlot::QuickAdd, HotkeySlot::Summon];

    fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    /// 和界面 keys.js 里的名字一致
    pub fn id(self) -> &'static str {
        match self {
            HotkeySlot::QuickAdd => "quickAdd",
            HotkeySlot::Summon => "summon",
        }
    }

    fn title(self) -> &'static str {
        match self {
            HotkeySlot::QuickAdd => "快速输入",
            HotkeySlot::Summon => "唤出 TODOT",
        }
    }

    pub fn default_shortcut(self) -> &'static str {
        match self {
            HotkeySlot::QuickAdd => "Ctrl+Space",
            HotkeySlot::Summon => "Ctrl+Shift+Space",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: String,
    pub canonical: String,
}

/// 校验并规范化快捷键字符串（例如 "alt+t" -> "Alt+T"）
pub fn parse_hotkey(raw: &str) -> Result<ParsedHotkey, String> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key_opt: Option<String> = None;

    for part in raw.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            "meta" | "cmd" | "command" | "win" | "super" => super_key = true,
            _ => {
                if key_opt.is_some() {
                    return Err("快捷键只能包含一个主键".to_string());
                }
                let norm = normalize_key_token(part)
                    .ok_or_else(|| format!("不支持的按键: {}", part))?;
                key_opt = Some(norm);
            }
        }
    }

    let key = key_opt.ok_or_else(|| "请包含一个有效主键（如 T、Space、F8）".to_string())?;
    // 单加 Shift 不算：Shift+A 就是大写的 A，占了它哪个软件都打不出来
    if !(ctrl || alt || super_key) && !is_function_key(&key) {
        return Err("普通按键要搭配 Ctrl / Alt / Cmd 使用".to_string());
    }

    let mut tokens: Vec<&str> = Vec::new();
    if ctrl {
        tokens.push("Ctrl");
    }
    if alt {
        tokens.push("Alt");
    }
    if shift {
        tokens.push("Shift");
    }
    if super_key {
        tokens.push("Super");
    }
    tokens.push(&key);
    let canonical = tokens.join("+");

    Ok(ParsedHotkey {
        ctrl,
        alt,
        shift,
        super_key,
        key,
        canonical,
    })
}

/// 给人看的写法："Alt+Super+N" 在 Mac 上是 "Option+Cmd+N"
pub fn shown(canonical: &str) -> String {
    let mac = cfg!(target_os = "macos");
    canonical
        .split('+')
        .map(|part| match part {
            "Alt" if mac => "Option",
            "Super" if mac => "Cmd",
            "Super" => "Win",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn is_function_key(k: &str) -> bool {
    if let Some(rest) = k.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            return (1..=12).contains(&n);
        }
    }
    false
}

fn normalize_key_token(token: &str) -> Option<String> {
    let t = token.trim();
    if t.len() == 1 {
        let ch = t.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(ch.to_ascii_uppercase().to_string());
        }
        if ch.is_ascii_digit() {
            return Some(ch.to_string());
        }
        return match ch {
            '`' | '~' => Some("Backquote".to_string()),
            '-' => Some("Minus".to_string()),
            '=' => Some("Equal".to_string()),
            '[' => Some("BracketLeft".to_string()),
            ']' => Some("BracketRight".to_string()),
            '\\' => Some("Backslash".to_string()),
            ';' => Some("Semicolon".to_string()),
            '\'' => Some("Quote".to_string()),
            ',' => Some("Comma".to_string()),
            '.' => Some("Period".to_string()),
            '/' => Some("Slash".to_string()),
            _ => None,
        };
    }

    let upper = t.to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(format!("F{}", n));
            }
        }
    }

    match upper.as_str() {
        "SPACE" | "SPACEBAR" => Some("Space".to_string()),
        "TAB" => Some("Tab".to_string()),
        "ENTER" | "RETURN" => Some("Enter".to_string()),
        "BACKQUOTE" => Some("Backquote".to_string()),
        "MINUS" => Some("Minus".to_string()),
        "EQUAL" => Some("Equal".to_string()),
        "BRACKETLEFT" => Some("BracketLeft".to_string()),
        "BRACKETRIGHT" => Some("BracketRight".to_string()),
        "BACKSLASH" => Some("Backslash".to_string()),
        "SEMICOLON" => Some("Semicolon".to_string()),
        "QUOTE" => Some("Quote".to_string()),
        "COMMA" => Some("Comma".to_string()),
        "PERIOD" => Some("Period".to_string()),
        "SLASH" => Some("Slash".to_string()),
        "INSERT" => Some("Insert".to_string()),
        "DELETE" => Some("Delete".to_string()),
        "HOME" => Some("Home".to_string()),
        "END" => Some("End".to_string()),
        "PAGEUP" => Some("PageUp".to_string()),
        "PAGEDOWN" => Some("PageDown".to_string()),
        "UP" | "ARROWUP" => Some("Up".to_string()),
        "DOWN" | "ARROWDOWN" => Some("Down".to_string()),
        "LEFT" | "ARROWLEFT" => Some("Left".to_string()),
        "RIGHT" | "ARROWRIGHT" => Some("Right".to_string()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;
    use std::sync::{mpsc, Mutex};
    use std::thread;

    use super::{shown, HotkeySlot, ParsedHotkey};

    const WM_HOTKEY: u32 = 0x0312;
    const WM_APP_REBIND: u32 = 0x8001;
    const HOTKEY_ID: i32 = 0x5444; // "TD"，第几个快捷键就再加几

    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    const SW_RESTORE: i32 = 9;

    #[repr(C)]
    #[derive(Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        fn PeekMessageW(
            lp_msg: *mut MSG,
            hwnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
            w_remove_msg: u32,
        ) -> i32;
        fn GetMessageW(
            lp_msg: *mut MSG,
            hwnd: isize,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn PostThreadMessageW(
            id_thread: u32,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> i32;
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn BringWindowToTop(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn IsHungAppWindow(hwnd: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetLastError() -> u32;
    }

    fn key_to_vk(key: &str) -> Option<u32> {
        if key.len() == 1 {
            let b = key.as_bytes()[0];
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                return Some(b as u32);
            }
        }
        if let Some(rest) = key.strip_prefix('F') {
            if let Ok(n) = rest.parse::<u32>() {
                if (1..=12).contains(&n) {
                    return Some(0x70 + (n - 1)); // VK_F1..VK_F12
                }
            }
        }
        match key {
            "Space" => Some(0x20),
            "Tab" => Some(0x09),
            "Enter" => Some(0x0D),
            "Backquote" => Some(0xC0),    // VK_OEM_3
            "Minus" => Some(0xBD),        // VK_OEM_MINUS
            "Equal" => Some(0xBB),        // VK_OEM_PLUS
            "BracketLeft" => Some(0xDB),  // VK_OEM_4
            "BracketRight" => Some(0xDD), // VK_OEM_6
            "Backslash" => Some(0xDC),    // VK_OEM_5
            "Semicolon" => Some(0xBA),    // VK_OEM_1
            "Quote" => Some(0xDE),        // VK_OEM_7
            "Comma" => Some(0xBC),        // VK_OEM_COMMA
            "Period" => Some(0xBE),       // VK_OEM_PERIOD
            "Slash" => Some(0xBF),        // VK_OEM_2
            "Insert" => Some(0x2D),
            "Delete" => Some(0x2E),
            "Home" => Some(0x24),
            "End" => Some(0x23),
            "PageUp" => Some(0x21),
            "PageDown" => Some(0x22),
            "Up" => Some(0x26),
            "Down" => Some(0x28),
            "Left" => Some(0x25),
            "Right" => Some(0x27),
            _ => None,
        }
    }

    fn mods_to_win(p: &ParsedHotkey) -> u32 {
        let mut m = MOD_NOREPEAT;
        if p.alt {
            m |= MOD_ALT;
        }
        if p.ctrl {
            m |= MOD_CONTROL;
        }
        if p.shift {
            m |= MOD_SHIFT;
        }
        if p.super_key {
            m |= MOD_WIN;
        }
        m
    }

    struct RebindReq {
        slot: HotkeySlot,
        want: Option<ParsedHotkey>,
        reply: mpsc::Sender<Result<bool, String>>,
    }

    pub struct Backend {
        thread_id: u32,
        requests: Mutex<mpsc::Sender<RebindReq>>,
    }

    /// 在监听线程里换掉一个组合；新的注册不上，旧的原样留着
    unsafe fn rebind(
        live: &mut Option<(u32, u32)>,
        id: i32,
        want: Option<&ParsedHotkey>,
    ) -> Result<bool, String> {
        let Some(p) = want else {
            if live.take().is_some() {
                let _ = UnregisterHotKey(0, id);
            }
            return Ok(false);
        };
        let vk = key_to_vk(&p.key).ok_or_else(|| format!("不支持的按键: {}", p.key))?;
        let combo = (mods_to_win(p), vk);
        if *live == Some(combo) {
            return Ok(true);
        }
        let prev = live.take();
        if prev.is_some() {
            let _ = UnregisterHotKey(0, id);
        }
        if RegisterHotKey(0, id, combo.0, combo.1) != 0 {
            *live = Some(combo);
            return Ok(true);
        }
        let code = GetLastError();
        if let Some((mods, vk)) = prev {
            if RegisterHotKey(0, id, mods, vk) != 0 {
                *live = prev;
            }
        }
        let name = shown(&p.canonical);
        Err(if code == 1409 {
            format!("{name} 已经被别的软件占了，换一个吧")
        } else {
            format!("{name} 注册不上（错误码 {code}）")
        })
    }

    impl Backend {
        pub fn start<F>(on_trigger: F) -> Self
        where
            F: Fn(HotkeySlot) + Send + Sync + 'static,
        {
            let (tid_tx, tid_rx) = mpsc::channel::<u32>();
            let (req_tx, req_rx) = mpsc::channel::<RebindReq>();

            thread::spawn(move || unsafe {
                // 强制建立当前线程消息队列，确保 PostThreadMessageW 立即可达
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, 0, 0, 0, 0);
                let _ = tid_tx.send(GetCurrentThreadId());

                let mut live: [Option<(u32, u32)>; HotkeySlot::ALL.len()] = Default::default();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    if msg.message == WM_HOTKEY {
                        let slot = msg
                            .w_param
                            .checked_sub(HOTKEY_ID as usize)
                            .and_then(HotkeySlot::from_index);
                        if let Some(slot) = slot {
                            on_trigger(slot);
                        }
                    } else if msg.message == WM_APP_REBIND {
                        while let Ok(req) = req_rx.try_recv() {
                            let i = req.slot as usize;
                            let res = rebind(&mut live[i], HOTKEY_ID + i as i32, req.want.as_ref());
                            let _ = req.reply.send(res);
                        }
                    }
                }
            });

            Self {
                thread_id: tid_rx.recv().unwrap_or(0),
                requests: Mutex::new(req_tx),
            }
        }

        pub fn bind(&self, slot: HotkeySlot, want: Option<&ParsedHotkey>) -> Result<bool, String> {
            if self.thread_id == 0 {
                return Err("快捷键监听线程未就绪".to_string());
            }
            let (reply, outcome) = mpsc::channel();
            self.requests
                .lock()
                .map_err(|_| "快捷键状态锁异常".to_string())?
                .send(RebindReq {
                    slot,
                    want: want.cloned(),
                    reply,
                })
                .map_err(|_| "快捷键监听线程已退出".to_string())?;
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_APP_REBIND, 0, 0);
            }
            outcome
                .recv_timeout(std::time::Duration::from_secs(2))
                .map_err(|_| "更新全局快捷键超时".to_string())?
        }
    }

    pub fn get_foreground_hwnd() -> isize {
        unsafe { GetForegroundWindow() }
    }

    pub fn force_foreground_hwnd(target_hwnd: isize) {
        if target_hwnd == 0 {
            return;
        }
        unsafe {
            if IsIconic(target_hwnd) != 0 {
                let _ = ShowWindow(target_hwnd, SW_RESTORE);
            }
            if SetForegroundWindow(target_hwnd) != 0 {
                return;
            }
            let fg = GetForegroundWindow();
            if fg == 0 || fg == target_hwnd {
                let _ = BringWindowToTop(target_hwnd);
                let _ = SetForegroundWindow(target_hwnd);
                return;
            }
            if IsHungAppWindow(fg) != 0 {
                let _ = BringWindowToTop(target_hwnd);
                let _ = SetForegroundWindow(target_hwnd);
                return;
            }
            let fg_tid = GetWindowThreadProcessId(fg, ptr::null_mut());
            let target_tid = GetWindowThreadProcessId(target_hwnd, ptr::null_mut());
            let attach_tid = if target_tid != 0 {
                target_tid
            } else {
                GetCurrentThreadId()
            };
            if fg_tid != 0 && fg_tid != attach_tid {
                let attached = AttachThreadInput(fg_tid, attach_tid, 1) != 0;
                let _ = BringWindowToTop(target_hwnd);
                let _ = SetForegroundWindow(target_hwnd);
                if attached {
                    let _ = AttachThreadInput(fg_tid, attach_tid, 0);
                }
            }
        }
    }

    pub fn restore_foreground_hwnd(prev_hwnd: isize, self_hwnd: isize) {
        if prev_hwnd == 0 || prev_hwnd == self_hwnd {
            return;
        }
        unsafe {
            if IsWindow(prev_hwnd) != 0 {
                let _ = SetForegroundWindow(prev_hwnd);
            }
        }
    }

    /// 窗口藏起来后，Windows 自己会把焦点交给下一扇窗
    pub fn window_behind() -> isize {
        0
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Mutex, OnceLock};

    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{class, msg_send};
    use objc2_foundation::ns_string;

    use super::{shown, HotkeySlot, ParsedHotkey};

    const K_EVENT_CLASS_KEYBOARD: u32 = 0x6b65_7962; // 'keyb'
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
    const K_EVENT_PARAM_DIRECT_OBJECT: u32 = 0x2d2d_2d2d; // '----'
    const TYPE_EVENT_HOT_KEY_ID: u32 = 0x686b_6964; // 'hkid'
    const EVENT_HOT_KEY_EXISTS: i32 = -9878;
    const HOTKEY_SIGNATURE: u32 = 0x5444_4F54; // 'TDOT'

    const CMD_KEY: u32 = 1 << 8;
    const SHIFT_KEY: u32 = 1 << 9;
    const OPTION_KEY: u32 = 1 << 11;
    const CONTROL_KEY: u32 = 1 << 12;

    #[repr(C)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    type EventHandlerFn =
        extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            in_target: *mut c_void,
            in_handler: EventHandlerFn,
            in_num_types: u32,
            in_list: *const EventTypeSpec,
            in_user_data: *mut c_void,
            out_ref: *mut *mut c_void,
        ) -> i32;
        fn RegisterEventHotKey(
            in_hot_key_code: u32,
            in_hot_key_modifiers: u32,
            in_hot_key_id: EventHotKeyID,
            in_target: *mut c_void,
            in_options: u32,
            out_ref: *mut *mut c_void,
        ) -> i32;
        fn UnregisterEventHotKey(in_hot_key: *mut c_void) -> i32;
        fn GetEventParameter(
            in_event: *mut c_void,
            in_name: u32,
            in_desired_type: u32,
            out_actual_type: *mut u32,
            in_buffer_size: usize,
            out_actual_size: *mut usize,
            out_data: *mut c_void,
        ) -> i32;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut NSObject;
    }

    type Trigger = Box<dyn Fn(HotkeySlot) + Send + Sync>;
    static MAC_CALLBACK: OnceLock<Trigger> = OnceLock::new();

    extern "C" fn carbon_hotkey_handler(
        _next_handler: *mut c_void,
        event: *mut c_void,
        _user_data: *mut c_void,
    ) -> i32 {
        let mut id = EventHotKeyID::default();
        let rc = unsafe {
            GetEventParameter(
                event,
                K_EVENT_PARAM_DIRECT_OBJECT,
                TYPE_EVENT_HOT_KEY_ID,
                ptr::null_mut(),
                std::mem::size_of::<EventHotKeyID>(),
                ptr::null_mut(),
                &mut id as *mut EventHotKeyID as *mut c_void,
            )
        };
        if rc == 0 && id.signature == HOTKEY_SIGNATURE {
            if let (Some(cb), Some(slot)) =
                (MAC_CALLBACK.get(), HotkeySlot::from_index(id.id as usize))
            {
                cb(slot);
            }
        }
        0
    }

    fn key_to_mac_keycode(key: &str) -> Option<u32> {
        match key {
            "A" => Some(0x00),
            "S" => Some(0x01),
            "D" => Some(0x02),
            "F" => Some(0x03),
            "H" => Some(0x04),
            "G" => Some(0x05),
            "Z" => Some(0x06),
            "X" => Some(0x07),
            "C" => Some(0x08),
            "V" => Some(0x09),
            "B" => Some(0x0B),
            "Q" => Some(0x0C),
            "W" => Some(0x0D),
            "E" => Some(0x0E),
            "R" => Some(0x0F),
            "Y" => Some(0x10),
            "T" => Some(0x11),
            "1" => Some(0x12),
            "2" => Some(0x13),
            "3" => Some(0x14),
            "4" => Some(0x15),
            "6" => Some(0x16),
            "5" => Some(0x17),
            "Equal" => Some(0x18),
            "9" => Some(0x19),
            "7" => Some(0x1A),
            "Minus" => Some(0x1B),
            "8" => Some(0x1C),
            "0" => Some(0x1D),
            "BracketRight" => Some(0x1E),
            "O" => Some(0x1F),
            "U" => Some(0x20),
            "BracketLeft" => Some(0x21),
            "I" => Some(0x22),
            "P" => Some(0x23),
            "Enter" => Some(0x24),
            "L" => Some(0x25),
            "J" => Some(0x26),
            "Quote" => Some(0x27),
            "K" => Some(0x28),
            "Semicolon" => Some(0x29),
            "Backslash" => Some(0x2A),
            "Comma" => Some(0x2B),
            "Slash" => Some(0x2C),
            "N" => Some(0x2D),
            "M" => Some(0x2E),
            "Period" => Some(0x2F),
            "Tab" => Some(0x30),
            "Space" => Some(0x31),
            "Backquote" => Some(0x32),
            "F1" => Some(0x7A),
            "F2" => Some(0x78),
            "F3" => Some(0x63),
            "F4" => Some(0x76),
            "F5" => Some(0x60),
            "F6" => Some(0x61),
            "F7" => Some(0x62),
            "F8" => Some(0x64),
            "F9" => Some(0x65),
            "F10" => Some(0x6D),
            "F11" => Some(0x67),
            "F12" => Some(0x6F),
            "Left" => Some(0x7B),
            "Right" => Some(0x7C),
            "Down" => Some(0x7D),
            "Up" => Some(0x7E),
            _ => None,
        }
    }

    fn mods_to_mac(p: &ParsedHotkey) -> u32 {
        let mut m = 0u32;
        if p.ctrl {
            m |= CONTROL_KEY;
        }
        if p.alt {
            m |= OPTION_KEY;
        }
        if p.shift {
            m |= SHIFT_KEY;
        }
        if p.super_key {
            m |= CMD_KEY;
        }
        m
    }

    /// 正生效的一个组合：(键码, 修饰键, 系统给的句柄)
    type Live = Option<(u32, u32, usize)>;

    pub struct Backend {
        live: Mutex<[Live; HotkeySlot::ALL.len()]>,
    }

    impl Backend {
        pub fn start<F>(on_trigger: F) -> Self
        where
            F: Fn(HotkeySlot) + Send + Sync + 'static,
        {
            let _ = MAC_CALLBACK.set(Box::new(on_trigger));
            unsafe {
                let spec = EventTypeSpec {
                    event_class: K_EVENT_CLASS_KEYBOARD,
                    event_kind: K_EVENT_HOT_KEY_PRESSED,
                };
                let mut handler_ref: *mut c_void = ptr::null_mut();
                let _ = InstallEventHandler(
                    GetApplicationEventTarget(),
                    carbon_hotkey_handler,
                    1,
                    &spec,
                    ptr::null_mut(),
                    &mut handler_ref,
                );
            }
            Self {
                live: Mutex::new(Default::default()),
            }
        }

        /// 换掉一个组合；新的注册不上，旧的原样留着
        pub fn bind(&self, slot: HotkeySlot, want: Option<&ParsedHotkey>) -> Result<bool, String> {
            let mut guard = self
                .live
                .lock()
                .map_err(|_| "快捷键状态锁异常".to_string())?;
            let live = &mut guard[slot as usize];
            let next = match want {
                None => None,
                Some(p) => {
                    let code = key_to_mac_keycode(&p.key)
                        .ok_or_else(|| format!("不支持的按键: {}", p.key))?;
                    let mods = mods_to_mac(p);
                    if matches!(live, Some((c, m, _)) if (*c, *m) == (code, mods)) {
                        return Ok(true);
                    }
                    let id = EventHotKeyID {
                        signature: HOTKEY_SIGNATURE,
                        id: slot as u32,
                    };
                    let mut handle: *mut c_void = ptr::null_mut();
                    let rc = unsafe {
                        RegisterEventHotKey(
                            code,
                            mods,
                            id,
                            GetApplicationEventTarget(),
                            0,
                            &mut handle,
                        )
                    };
                    if rc != 0 || handle.is_null() {
                        let name = shown(&p.canonical);
                        return Err(if rc == EVENT_HOT_KEY_EXISTS {
                            format!("{name} 已经被占了，换一个吧")
                        } else {
                            format!("{name} 注册不上（错误码 {rc}）")
                        });
                    }
                    Some((code, mods, handle as usize))
                }
            };
            let active = next.is_some();
            if let Some((_, _, old)) = std::mem::replace(live, next) {
                unsafe {
                    let _ = UnregisterEventHotKey(old as *mut c_void);
                }
            }
            Ok(active)
        }
    }

    /// Mac 上按软件记，不按窗口：这几个函数里的 hwnd 是软件的进程号，自己在最前面时为 0
    pub fn get_foreground_hwnd() -> isize {
        let pid: i32 = unsafe {
            let workspace: Retained<NSObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
            let app: Option<Retained<NSObject>> = msg_send![&workspace, frontmostApplication];
            app.map(|a| msg_send![&a, processIdentifier]).unwrap_or(0)
        };
        if pid <= 0 || pid as u32 == std::process::id() {
            0
        } else {
            pid as isize
        }
    }

    pub fn force_foreground_hwnd(_target_hwnd: isize) {}

    /// 把键盘还给原来那个软件
    pub fn restore_foreground_hwnd(prev_hwnd: isize, _self_hwnd: isize) {
        if prev_hwnd <= 0 {
            return;
        }
        unsafe {
            let app: Option<Retained<NSObject>> = msg_send![
                class!(NSRunningApplication),
                runningApplicationWithProcessIdentifier: prev_hwnd as i32
            ];
            if let Some(app) = app {
                let _: bool = msg_send![&app, activateWithOptions: 0usize];
            }
        }
    }

    /// 没记下从哪来（用户自己点进 TODOT 的）：叠在最前面的那扇普通窗口是谁的，就还给谁
    pub fn window_behind() -> isize {
        const ON_SCREEN_ONLY: u32 = 1;
        const NO_DESKTOP: u32 = 1 << 4;
        unsafe {
            let raw = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | NO_DESKTOP, 0);
            let Some(list) = Retained::from_raw(raw) else {
                return 0;
            };
            let number = |entry: &NSObject, key: &objc2_foundation::NSString| -> i32 {
                let value: Option<Retained<NSObject>> = msg_send![entry, objectForKey: key];
                value.map(|v| msg_send![&v, intValue]).unwrap_or(-1)
            };
            let count: usize = msg_send![&list, count];
            for i in 0..count {
                let entry: Retained<NSObject> = msg_send![&list, objectAtIndex: i];
                let pid = number(&entry, ns_string!("kCGWindowOwnerPID"));
                let layer = number(&entry, ns_string!("kCGWindowLayer"));
                if layer == 0 && pid > 0 && pid as u32 != std::process::id() {
                    return pid as isize;
                }
            }
        }
        0
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use super::{HotkeySlot, ParsedHotkey};

    pub struct Backend;

    impl Backend {
        pub fn start<F>(_on_trigger: F) -> Self
        where
            F: Fn(HotkeySlot) + Send + Sync + 'static,
        {
            Self
        }

        pub fn bind(&self, _slot: HotkeySlot, want: Option<&ParsedHotkey>) -> Result<bool, String> {
            match want {
                None => Ok(false),
                Some(_) => Err("当前系统暂不支持全局快捷键".to_string()),
            }
        }
    }

    pub fn get_foreground_hwnd() -> isize {
        0
    }
    pub fn force_foreground_hwnd(_target_hwnd: isize) {}
    pub fn restore_foreground_hwnd(_prev_hwnd: isize, _self_hwnd: isize) {}
    pub fn window_behind() -> isize {
        0
    }
}

pub use platform::{
    force_foreground_hwnd, get_foreground_hwnd, restore_foreground_hwnd, window_behind,
};

pub struct HotkeyManager {
    backend: platform::Backend,
    status: Mutex<[HotkeyStatus; HotkeySlot::ALL.len()]>,
}

impl HotkeyManager {
    pub fn start<F>(on_trigger: F) -> Self
    where
        F: Fn(HotkeySlot) + Send + Sync + 'static,
    {
        Self {
            backend: platform::Backend::start(on_trigger),
            status: Mutex::new(HotkeySlot::ALL.map(|slot| HotkeyStatus {
                enabled: false,
                shortcut: slot.default_shortcut().to_string(),
                active: false,
                error: None,
            })),
        }
    }

    /// 用户改了一个：成了就换上，不成就报原因，原来那个照旧能用
    pub fn apply(
        &self,
        slot: HotkeySlot,
        enabled: bool,
        shortcut: &str,
    ) -> Result<HotkeyStatus, String> {
        let parsed = parse_hotkey(shortcut)?;
        let mut all = self
            .status
            .lock()
            .map_err(|_| "快捷键状态锁异常".to_string())?;
        if enabled {
            let taken = HotkeySlot::ALL.into_iter().find(|other| {
                let st = &all[*other as usize];
                *other != slot && st.enabled && st.shortcut == parsed.canonical
            });
            if let Some(other) = taken {
                let name = shown(&parsed.canonical);
                return Err(format!("{name} 已经给「{}」了", other.title()));
            }
        }
        let active = self.backend.bind(slot, enabled.then_some(&parsed))?;
        let st = HotkeyStatus {
            enabled,
            shortcut: parsed.canonical,
            active,
            error: None,
        };
        all[slot as usize] = st.clone();
        Ok(st)
    }

    /// 启动、换数据目录时照存好的来；注册不上就记下原因，给设置页看
    pub fn load(&self, settings: &AppSettings) {
        // 先都放掉，免得新旧两份设置互相撞
        for slot in HotkeySlot::ALL {
            let _ = self.apply(slot, false, slot.default_shortcut());
        }
        for slot in HotkeySlot::ALL {
            let (enabled, shortcut) = match slot {
                HotkeySlot::QuickAdd => (settings.hotkey_enabled, &settings.quick_add_hotkey),
                HotkeySlot::Summon => (settings.summon_enabled, &settings.summon_hotkey),
            };
            let Err(why) = self.apply(slot, enabled, shortcut) else {
                continue;
            };
            if let Ok(mut all) = self.status.lock() {
                all[slot as usize] = HotkeyStatus {
                    enabled,
                    shortcut: shortcut.clone(),
                    active: false,
                    error: Some(why),
                };
            }
        }
    }

    pub fn status(&self) -> HotkeyStatuses {
        let all = self.status.lock().unwrap_or_else(|e| e.into_inner());
        HotkeyStatuses {
            quick_add: all[HotkeySlot::QuickAdd as usize].clone(),
            summon: all[HotkeySlot::Summon as usize].clone(),
        }
    }
}

#[derive(Default)]
pub struct QuickAddSession {
    pub active: bool,
    pub was_hidden: bool,
    pub was_shaded: bool,
    pub prev_hwnd: isize,
}

/// 清单被唤出之前是什么样，再按一次好还回去
#[derive(Default)]
pub struct SummonSession {
    pub prev_hwnd: isize,
    pub was_visible: bool,
    pub was_shaded: bool,
}

pub struct ManagedHotkey {
    pub inner: HotkeyManager,
    pub session: Mutex<QuickAddSession>,
    pub summon: Mutex<SummonSession>,
    pub recording: AtomicBool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes_valid_hotkeys() {
        let p1 = parse_hotkey("alt+t").unwrap();
        assert_eq!(p1.canonical, "Alt+T");
        assert!(p1.alt && !p1.ctrl && !p1.shift && !p1.super_key);

        let p2 = parse_hotkey("Shift + ctrl + space").unwrap();
        assert_eq!(p2.canonical, "Ctrl+Shift+Space");

        let p3 = parse_hotkey("f8").unwrap();
        assert_eq!(p3.canonical, "F8");

        let p4 = parse_hotkey("cmd+opt+n").unwrap();
        assert_eq!(p4.canonical, "Alt+Super+N");
    }

    #[test]
    fn rejects_invalid_or_unmodified_hotkeys() {
        assert!(parse_hotkey("a").is_err());
        assert!(parse_hotkey("Space").is_err());
        assert!(parse_hotkey("Ctrl+Alt").is_err());
        assert!(parse_hotkey("Alt+A+B").is_err());
        assert!(parse_hotkey("Shift+A").is_err());
        assert!(parse_hotkey("Shift+F8").is_ok());
    }

    #[test]
    fn slots_line_up_with_what_the_system_reports_back() {
        for (i, slot) in HotkeySlot::ALL.into_iter().enumerate() {
            assert_eq!(slot as usize, i);
            assert_eq!(HotkeySlot::from_index(i), Some(slot));
            assert_eq!(
                parse_hotkey(slot.default_shortcut()).unwrap().canonical,
                slot.default_shortcut()
            );
            let named: HotkeySlot = serde_json::from_str(&format!("\"{}\"", slot.id())).unwrap();
            assert_eq!(named, slot);
        }
        assert_eq!(HotkeySlot::from_index(HotkeySlot::ALL.len()), None);
    }
}
