//! 跨平台原生系统剪贴板读取（支持复制的文件列表与截图位图）
//! - Windows: 直接调用 Win32 Clipboard API 读取 CF_HDROP（资源管理器复制的文件）、PNG 与 CF_DIB 位图
//! - macOS:   调用 AppKit NSPasteboard 读取 Finder 复制的文件 URL 与剪贴板截图

use std::fs;
use std::path::Path;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::Local;

use crate::models::ClipboardStagedItem;

pub fn guess_mime_from_ext(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "json" => "application/json",
        "csv" => "text/csv",
        "doc" | "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" | "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" | "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" | "7z" | "rar" => "application/zip",
        _ => "application/octet-stream",
    }
}

pub fn is_image_mime_or_ext(mime: &str, name: &str) -> bool {
    if mime.to_ascii_lowercase().starts_with("image/") {
        return true;
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg")
}

fn staged_from_path(path: &Path) -> Option<ClipboardStagedItem> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_string();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let mime = guess_mime_from_ext(ext).to_string();
    let is_img = is_image_mime_or_ext(&mime, &name);

    // 若是小图片（<= 4MB），同时附带预览 dataUrl，方便主输入框直接展示缩略图
    let preview = if is_img && meta.len() <= 4 * 1024 * 1024 {
        fs::read(path)
            .ok()
            .map(|b| format!("data:{};base64,{}", mime, BASE64.encode(b)))
    } else {
        None
    };

    Some(ClipboardStagedItem {
        kind: if is_img { "image" } else { "file" }.to_string(),
        name,
        mime,
        size_bytes: meta.len(),
        source_path: Some(path.display().to_string()),
        data_url: preview,
    })
}

#[cfg(target_os = "windows")]
pub fn read_system_clipboard() -> Result<Vec<ClipboardStagedItem>, String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr;
    use std::slice;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> isize;
        fn RegisterClipboardFormatA(name: *const u8) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(hmem: isize) -> *const u8;
        fn GlobalUnlock(hmem: isize) -> i32;
        fn GlobalSize(hmem: isize) -> usize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(hdrop: isize, ifile: u32, lpszfile: *mut u16, cch: u32) -> u32;
    }

    struct ClipGuard;
    impl Drop for ClipGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(0) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        if !opened {
            return Err("无法访问系统剪贴板".to_string());
        }
        let _guard = ClipGuard;

        // 1. 优先读取资源管理器复制的文件（CF_HDROP = 15）
        const CF_HDROP: u32 = 15;
        if IsClipboardFormatAvailable(CF_HDROP) != 0 {
            let hdrop = GetClipboardData(CF_HDROP);
            if hdrop != 0 {
                let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, ptr::null_mut(), 0);
                let mut results = Vec::new();
                for i in 0..count {
                    let len = DragQueryFileW(hdrop, i, ptr::null_mut(), 0);
                    if len == 0 {
                        continue;
                    }
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let written = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1);
                    if written > 0 {
                        let path = PathBuf::from(OsString::from_wide(&buf[..written as usize]));
                        if let Some(staged) = staged_from_path(&path) {
                            results.push(staged);
                        }
                    }
                }
                if !results.is_empty() {
                    return Ok(results);
                }
            }
        }

        // 2. 读取原生 PNG 截图（微信 / QQ / Win11 截图工具 / 浏览器复制图片）
        let png_fmt = RegisterClipboardFormatA(b"PNG\0".as_ptr());
        if png_fmt != 0 && IsClipboardFormatAvailable(png_fmt) != 0 {
            let hmem = GetClipboardData(png_fmt);
            if hmem != 0 {
                let size = GlobalSize(hmem);
                let ptr_data = GlobalLock(hmem);
                if !ptr_data.is_null() && size > 8 {
                    let bytes = slice::from_raw_parts(ptr_data, size).to_vec();
                    let _ = GlobalUnlock(hmem);
                    let name = format!("截图-{}.png", Local::now().format("%H%M%S"));
                    let data_url = format!("data:image/png;base64,{}", BASE64.encode(&bytes));
                    return Ok(vec![ClipboardStagedItem {
                        kind: "image".to_string(),
                        name,
                        mime: "image/png".to_string(),
                        size_bytes: bytes.len() as u64,
                        source_path: None,
                        data_url: Some(data_url),
                    }]);
                }
                if !ptr_data.is_null() {
                    let _ = GlobalUnlock(hmem);
                }
            }
        }

        // 3. 回退读取经典位图 CF_DIB = 8，封装为标准 BMP（WebView2 原生支持展示）
        const CF_DIB: u32 = 8;
        if IsClipboardFormatAvailable(CF_DIB) != 0 {
            let hmem = GetClipboardData(CF_DIB);
            if hmem != 0 {
                let dib_size = GlobalSize(hmem);
                let ptr_data = GlobalLock(hmem);
                if !ptr_data.is_null() && dib_size >= 40 {
                    let dib = slice::from_raw_parts(ptr_data, dib_size);
                    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
                    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
                    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
                    let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);

                    let palette_bytes: u32 = if bit_count <= 8 {
                        let colors = if clr_used > 0 { clr_used } else { 1u32 << bit_count };
                        colors * 4
                    } else if compression == 3 && header_size == 40 {
                        // BI_BITFIELDS 附带 3 个 DWORD 掩码
                        12
                    } else {
                        clr_used * 4
                    };

                    let pixel_offset = 14u32.saturating_add(header_size).saturating_add(palette_bytes);
                    let total_size = 14u32.saturating_add(dib_size as u32);

                    let mut bmp = Vec::with_capacity(14 + dib_size);
                    bmp.extend_from_slice(b"BM");
                    bmp.extend_from_slice(&total_size.to_le_bytes());
                    bmp.extend_from_slice(&0u32.to_le_bytes());
                    bmp.extend_from_slice(&pixel_offset.to_le_bytes());
                    bmp.extend_from_slice(dib);

                    let _ = GlobalUnlock(hmem);
                    let name = format!("截图-{}.bmp", Local::now().format("%H%M%S"));
                    let data_url = format!("data:image/bmp;base64,{}", BASE64.encode(&bmp));
                    return Ok(vec![ClipboardStagedItem {
                        kind: "image".to_string(),
                        name,
                        mime: "image/bmp".to_string(),
                        size_bytes: bmp.len() as u64,
                        source_path: None,
                        data_url: Some(data_url),
                    }]);
                }
                if !ptr_data.is_null() {
                    let _ = GlobalUnlock(hmem);
                }
            }
        }
    }

    Ok(Vec::new())
}

#[cfg(target_os = "macos")]
pub fn read_system_clipboard() -> Result<Vec<ClipboardStagedItem>, String> {
    use std::path::PathBuf;
    use std::process::Command;

    // 1. 使用内置 JXA 读取 NSPasteboard 文件 URL 列表
    let jxa_files = r#"
        ObjC.import('AppKit');
        var pb = $.NSPasteboard.generalPasteboard;
        var classes = $.NSArray.arrayWithObject($.NSURL.class);
        var opts = $.NSDictionary.dictionaryWithObjectForKey($(true), $.NSPasteboardURLReadingFileURLsOnlyKey);
        var urls = pb.readObjectsForClassesOptions(classes, opts);
        var out = [];
        if (urls) {
            for (var i = 0; i < urls.count; i++) {
                out.push(ObjC.unwrap(urls.objectAtIndex(i).path));
            }
        }
        JSON.stringify(out);
    "#;

    if let Ok(out) = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", jxa_files])
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Ok(paths) = serde_json::from_str::<Vec<String>>(txt.trim()) {
                let staged: Vec<ClipboardStagedItem> = paths
                    .iter()
                    .filter_map(|p| staged_from_path(&PathBuf::from(p)))
                    .collect();
                if !staged.is_empty() {
                    return Ok(staged);
                }
            }
        }
    }

    // 2. 读取 macOS 剪贴板 PNG / TIFF 截图
    let jxa_img = r#"
        ObjC.import('AppKit');
        var pb = $.NSPasteboard.generalPasteboard;
        var png = pb.dataForType($('public.png'));
        if (!png || png.isNil()) {
            var tiff = pb.dataForType($.NSPasteboardTypeTIFF);
            if (tiff && !tiff.isNil()) {
                var rep = $.NSBitmapImageRep.imageRepWithData(tiff);
                if (rep && !rep.isNil()) {
                    png = rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $.NSDictionary.dictionary);
                }
            }
        }
        png && !png.isNil() ? ObjC.unwrap(png.base64EncodedStringWithOptions(0)) : '';
    "#;

    if let Ok(out) = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", jxa_img])
        .output()
    {
        if out.status.success() {
            let b64 = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !b64.is_empty() {
                let bytes_len = (b64.len() * 3 / 4) as u64;
                let name = format!("截图-{}.png", Local::now().format("%H%M%S"));
                return Ok(vec![ClipboardStagedItem {
                    kind: "image".to_string(),
                    name,
                    mime: "image/png".to_string(),
                    size_bytes: bytes_len,
                    source_path: None,
                    data_url: Some(format!("data:image/png;base64,{}", b64)),
                }]);
            }
        }
    }

    Ok(Vec::new())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn read_system_clipboard() -> Result<Vec<ClipboardStagedItem>, String> {
    Ok(Vec::new())
}
