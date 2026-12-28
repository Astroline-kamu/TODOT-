//! 看大图的全屏窗口：整个软件里点图片都进这一扇（画面在 ui/viewer.*）
//! 谁打开的谁拿回焦点；它开着的时候，贴边的清单不收、快速输入框也不躲

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{Manager, WebviewWindow};

use crate::overlay;

pub const VIEWER_WINDOW_LABEL: &str = "image-viewer";

/// 要看的那张：存好的图给 `kind` 和 `file_name`，还没存的（暂存的附件）直接给 `data_url`
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ViewerImage {
    pub kind: String,
    pub file_name: String,
    pub name: String,
    pub mime: String,
    pub data_url: String,
    /// 打开它的那一页肯不肯让人在这儿删
    pub removable: bool,
}

#[derive(Default)]
struct Showing {
    image: Option<ViewerImage>,
    /// 从哪个窗口打开的
    from: String,
    from_hwnd: isize,
}

#[derive(Default)]
pub struct ManagedViewer {
    showing: Mutex<Showing>,
    creating: AtomicBool,
}

impl ManagedViewer {
    pub fn image(&self) -> Option<ViewerImage> {
        self.showing.lock().ok().and_then(|g| g.image.clone())
    }
}

pub fn is_open(app: &tauri::AppHandle) -> bool {
    app.try_state::<ManagedViewer>()
        .and_then(|v| v.showing.lock().ok().map(|g| g.image.is_some()))
        .unwrap_or(false)
}

pub fn open(from: &WebviewWindow, image: ViewerImage) {
    let app = from.app_handle().clone();
    let Some(viewer) = app.try_state::<ManagedViewer>() else {
        return;
    };
    if let Ok(mut g) = viewer.showing.lock() {
        *g = Showing {
            image: Some(image),
            from: from.label().to_string(),
            from_hwnd: overlay::hwnd(from).unwrap_or(0),
        };
    }

    if app.get_webview_window(VIEWER_WINDOW_LABEL).is_some() {
        present(&app);
        return;
    }
    if viewer.creating.swap(true, Ordering::SeqCst) {
        return;
    }
    let make = {
        let app = app.clone();
        move || {
            let built = overlay::build(&app, VIEWER_WINDOW_LABEL, "viewer.html", "TODOT 看图");
            if let Some(viewer) = app.try_state::<ManagedViewer>() {
                viewer.creating.store(false, Ordering::SeqCst);
                if built.is_err() {
                    viewer.showing.lock().map(|mut g| g.image = None).ok();
                }
            }
            present(&app);
        }
    };
    #[cfg(target_os = "windows")]
    std::thread::spawn(make);
    #[cfg(not(target_os = "windows"))]
    let _ = app.run_on_main_thread(make);
}

/// 把眼下要看的那张亮出来；窗口建好之前就关掉了的话，什么也不做
fn present(app: &tauri::AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let from_hwnd = handle.try_state::<ManagedViewer>().and_then(|v| {
            let g = v.showing.lock().ok()?;
            g.image.as_ref().map(|_| g.from_hwnd)
        });
        let (Some(from_hwnd), Some(win)) = (from_hwnd, handle.get_webview_window(VIEWER_WINDOW_LABEL)) else {
            return;
        };
        overlay::present(&handle, &win, from_hwnd);
        let _ = win.eval("window.__todotViewerOpen && window.__todotViewerOpen();");
    });
}

/// 关掉，焦点还给打开它的窗口；`remove` 时顺带让那边把这张图删了
pub fn close(app: &tauri::AppHandle, remove: bool) {
    let Some(from) = app.try_state::<ManagedViewer>().and_then(|v| {
        let mut g = v.showing.lock().ok()?;
        g.image.take().map(|_| std::mem::take(&mut g.from))
    }) else {
        return;
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = handle.get_webview_window(VIEWER_WINDOW_LABEL) {
            overlay::hide(&win);
            let _ = win.eval("window.__todotViewerDormant && window.__todotViewerDormant();");
        }
        let Some(back) = handle.get_webview_window(&from) else {
            return;
        };
        if from == "main" {
            crate::show_main_focused(&back);
        } else {
            #[cfg(target_os = "windows")]
            crate::hotkey::force_foreground_hwnd(overlay::hwnd(&back).unwrap_or(0));
            let _ = back.set_focus();
        }
        if remove {
            let _ = back.eval("window.__todotViewerRemove && window.__todotViewerRemove();");
        }
    });
}
