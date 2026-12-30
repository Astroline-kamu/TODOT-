<div align="center">

# TODOT

**English** | [简体中文](README.zh-CN.md)

*A palindrome for closing the loop — begin with the end in mind; only what has both a beginning and an end comes to fruition.*

[![Rust](https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri)](https://v2.tauri.app/)
[![SQLite](https://img.shields.io/badge/Storage-Local%20SQLite-003B57?style=flat-square&logo=sqlite)](https://www.sqlite.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-7FB2C9?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS-555?style=flat-square)](#build-from-source)

</div>

---

## Why `TODOT`?

`T-O-D-O-T` is a **palindrome** — it begins with `TODO` and loops back to a deliberate close.

Its symmetry comes from a quiet conviction: **begin with the end in mind; only endeavors with both a beginning and an end truly succeed.** From the moment an idea is captured, its deadline is already anchored. Unfinished items carry forward across days instead of disappearing overnight, overdue goals trigger unmistakable full-screen feedback, and every finished day leaves a permanent local record you can review and export.

Built with **Rust + Tauri v2 + SQLite**, TODOT is designed as a calm, always-on-desktop companion painted in Chinese ink wash (*水墨*).

**[Download the latest release](https://github.com/Astroline-kamu/TODOT-/releases/latest)** · Windows / macOS

---

## Key Features

### Ink-Wash Look & Desktop Ergonomics
- **Ink-Wash UI**: Two papers (**宣纸** Rice Paper, light & **夜墨** Night Ink, dark) that change into each other through ink or water drops spreading across the window, mountains that deepen as open items pile up, per-region frosting that follows the five shades of ink, `LXGW WenKai` + `LXGW WenKai Mono` typography, optional OS-native frosted glass (Windows 11 Acrylic / macOS `NSVisualEffectView`), and smooth cubic ease-out shade animation (`580 ↔ 90px` compact strip).
- **Brush-Stroke Time Bars**:
  - The day is one stroke across the top: full where it starts, dry where the evening ends, with a red sun travelling along it.
  - Every open item has a small boat and a rower on its own time line, moored on the far bank once it is due. The line's colour tells how close that is: ink for the days ahead, blue for today, yellow within two hours, red once it is late. The mountains slide past to the left, nearer ridges faster than distant ones, as if seen from a boat; fine ripples cross the water below, mist drifts between the peaks, and now and then geese pass.
  - A thin stroke under each card tracks elapsed time from creation to deadline (cinnabar for important items).
- **Screen-Edge Auto-Docking & 4-Corner Resize**: Drag near the left, right, or top screen edge to auto-snap, and the list tucks into a small slip showing the day so far and how many items are left. The slip follows your pointer from screen to screen, and touching it opens the list right there. If it covers something, drag it anywhere along the left, right or top edge; the seam between two monitors does not count as an edge. Drag any of the 4 corners to resize freely (`300×320` to `960×1200`), with size and position persisted across restarts.
- **Stays With You Across Desktops** (macOS): switch desktops or put another app in full screen and the list, the popup and the reminder are still there.

### Instant Capture & Rich Attachments
- **`Ctrl + Space` Spotlight Center Popup**: Customizable cross-platform global hotkey (`RegisterHotKey` on Windows, Carbon `RegisterEventHotKey` on macOS) opens a centered quick-input bar on your active monitor. Click outside or press `Esc` to dismiss — unfinished draft text, due time, priority, and pasted attachments persist to SQLite even if you quit the app.
- **Bring TODOT Up from Anywhere**: `Ctrl + Shift + Space` puts the list in front with the caret ready to type, whether it was hidden, folded or tucked into a screen edge. Press it again and it goes back to how it was, handing the keyboard to the app you came from.
- **Your Own Shortcuts**: Settings lists the two global shortcuts plus search, new notepad page and note-to-task. Click one and press the new combination; clashes are refused with the reason, `Backspace` turns a shortcut off, and one button restores the defaults.
- **Auto-Expanding Multi-Line Input**: Starts as a sleek single-line bar and expands seamlessly when typing long text or pressing `Shift + Enter` (first line becomes the title, subsequent lines automatically populate item details).
- **Native Clipboard Images & Files**: Press `Ctrl + V` / `Cmd + V` anywhere (main input, detail view, or Spotlight) to paste screenshots (`PNG` / `CF_DIB`) or local files copied in Windows Explorer / macOS Finder (`CF_HDROP` / `NSPasteboard`, zero-copy disk storage). Click any attached file to open with its system default app.
- **Full-Screen Picture Viewer**: Click any picture and it floats over a half-transparent wash on the current screen. Zoom around the pointer with the wheel or a pinch, without a limit, down to single pixels; drag to move, or use the minimap in the corner. Click the empty area, `✕` or `Esc` to close.

### Precision Time, Alerts & Closure
- **Custom 24-Hour Time Picker & Inline Calendar**: Completely replaces native `<input type="datetime-local">` with a keyboard/wheel-friendly `HH:MM` dial (type 4 digits like `1430` or scroll wheel), quick day pills (`Today / Tomorrow / Day After / Next Mon`), inline themed monthly calendar, 2×4 time slots, and relative shortcuts (`+30m / +1h / +2h / ±1d`). The edit page keeps it to three words (date, time, repeat): click one to change just that, and it folds away once you have picked.
- **Smart `17:30` Rollover**: New tasks default to `17:30` today and automatically roll forward to **tomorrow `17:30`** once local time reaches `17:30`.
- **Full-Screen Overdue Reminder**: When an unfinished goal reaches its deadline, ink seeps in from the edges of your active monitor and settles into a slowly breathing ring, over a border of bare paper that keeps it visible on dark desktops, while hills rise along the bottom (with an optional soft two-note chime), and a slip of paper in the middle shows what is due, with 1-click **Complete**, **Snooze +15m**, **Open Detail**, or **Esc** dismiss.
- **Recurring Tasks**: Repeat rules (`Daily`, `Weekdays`, `Weekly`) that automatically spawn the next occurrence upon completion.

### Tabbed Tag Notepad, Search, Review & Local-First Data
- **Tabbed Tag Notepad (`记事`)**: Write Markdown and see it laid out as you type: headings, bold, italics, highlights, lists, tick boxes, quotes, tables, code blocks and links. The marks stay hidden until the caret reaches them, and what gets saved is always the plain Markdown text. Plain writing gets colour too: a short line on its own after a blank one, with a list or a full sentence under it, is shown as a heading, and bits still to be settled, such as `【…】`, `（估）` or `待确认`, sit on yellow until you fill them in. Code blocks are syntax-highlighted: name the language after the fence (`java`, `sql`, `js`, …) or leave it out and it is guessed from the code; `text` or `log` keeps it plain. Pages sit on horizontal Tag tabs (`Ctrl+N` for a fresh page named after its first line, `+` to name it first, double-click rename, undoable soft-delete, per-page undo history, debounced SQLite auto-save, and snippet-to-todo conversion).
- **Pictures Anywhere on a Page**: Paste a screenshot, drop image files, or click `插图`. Pictures float over the text: drag them anywhere, resize by a corner, click for the full-screen viewer, right-click to copy, cut or delete, all undoable. Copy or export text and pictures together and each picture becomes a Markdown link at the spot it sits; paste that back into the notepad and it is a picture again.
- **Daily Retention, Review & Export**:
  - Historical unfinished tasks stay pinned in the top **Carryover** section until closed.
  - **History (`历史`)** view preserves every recorded day with a **7 / 30-day pure-SVG review trend chart** and exports any day on its own.
  - **Export (`导出`)** comes in two kinds everywhere, for today's list, a past day or a notepad page: straight to the clipboard, or to a `.txt / .md` file in a folder you pick.
  - **`Ctrl + F` Cross-Day Search**: Filter across titles, notes, and attachment filenames with status/date filters and match highlighting.
- **Local-First & Resilient**:
  - Data lives in local SQLite (`WAL` mode + incremental row writes + `WAL checkpoint` on clean exit). Defaults to `D:\TODOT` on Windows (`%APPDATA%\TODOT` fallback) and `~/Documents/TODOT` on macOS, freely switchable in Settings with auto-migration.
  - Built-in **15-step undo stack**, **one-click directory backup**, **OS single-instance guard**, and **cross-platform login auto-start**.
  - **Update notice**: once a day TODOT asks GitHub for the latest version number and shows one line with a link when there is a newer one. It never downloads or replaces anything by itself, this is its only network request, and you can switch it off in Settings.

---

## Keyboard Shortcuts

| Shortcut | Scope | Action |
| --- | --- | --- |
| `Ctrl + Space` *(customizable)* | Global | Toggle centered Spotlight quick-input popup |
| `Ctrl + Shift + Space` *(customizable)* | Global | Bring TODOT up / put it away |
| `Enter` / `Shift + Enter` | Quick-Add / Spotlight | Submit task / Insert newline (lines 2+ saved as detail notes) |
| `Ctrl + V` / `Cmd + V` | Main / Detail / Spotlight | Paste clipboard screenshots or Explorer / Finder files |
| `Ctrl + F` / `Cmd + F` *(customizable)* | Main Window | Open cross-day search & filters |
| `Alt + ←` / `Alt + →` | Detail View | Switch quickly to previous / next task |
| `Ctrl + Z` / `Cmd + Z` | Main Window | Undo last action (15-step history) |
| `Ctrl + N` / `Cmd + N` *(customizable)* | Main Window | Open a fresh notepad page |
| `Enter` | Tag Notepad | Continue the list (`-` `*` `+`, `1.` `1)` `1、`, `- [ ]`, `>`) and renumber what follows; on an empty item, step out |
| `Tab` / `Shift + Tab` | Tag Notepad | Indent / outdent, sub-items included |
| `Ctrl + Enter` | Tag Notepad | Tick / untick `- [ ]` (or click the box); turns a plain line into one |
| `Alt + ↑` / `Alt + ↓` | Tag Notepad | Move the line up / down |
| `Ctrl + Shift + 7` / `8` / `9` | Tag Notepad | Toggle numbered / bulleted / checkbox list |
| `Ctrl + B` / `I` / `E` / `K` | Tag Notepad | Bold / italic / inline code / link (`Cmd` on macOS); with text selected, typing `*` `_` `` ` `` `~` `=` wraps it |
| `Ctrl + Shift + X` / `H` | Tag Notepad | Strikethrough / highlight |
| `Ctrl + Tab`, `Ctrl + 1`–`9` | Tag Notepad | Next page (`Shift` for previous) / jump to page N |
| `F2` | Tag Notepad | Rename the page |
| `Ctrl + Shift + Enter` *(customizable)* | Tag Notepad | Turn the selection or current line into a task |
| `Esc` | Any Subview / Overlay | Close current overlay / drawer / view cleanly |

---

## Project Structure

```text
.
├── app/                   # Rust + Tauri v2 desktop application
│   ├── src/
│   │   ├── main.rs        # Binary entry point
│   │   ├── lib.rs         # Tauri setup, tray, window lifecycle & IPC commands
│   │   ├── instance.rs    # OS-level single-instance guard
│   │   ├── autostart.rs   # Windows Registry / macOS LaunchAgents auto-start
│   │   ├── storage.rs     # SQLite WAL persistence, incremental CRUD, backup & export
│   │   ├── hotkey.rs      # Native Win32 / macOS Carbon global hotkey engine
│   │   ├── spotlight.rs   # Centered quick-add Spotlight popup controller
│   │   ├── screen.rs      # macOS: follow the screen in use and every desktop
│   │   ├── dock.rs        # Screen-edge auto-snap & retract/hover-expand engine
│   │   ├── edge.rs        # macOS: the draggable mark at the screen edge
│   │   ├── edge_win.rs    # Windows: the same mark, on Win32
│   │   ├── alert.rs       # Overdue watcher & full-screen ink reminder
│   │   ├── viewer.rs      # Full-screen picture viewer
│   │   ├── clipboard.rs   # Native clipboard reader (images + file drops)
│   │   └── models.rs      # Shared Serde IPC data models
│   └── ui/                # Zero-framework vanilla HTML / CSS / JS frontend
└── prototype/             # Early standalone HTML prototype (reference)
```

---

## Build from Source

### Prerequisites
- **Rust** `1.95+` (keep `app/Cargo.lock` intact for reproducible builds)
- **Windows**: Visual Studio Build Tools (MSVC) & WebView2 Runtime (pre-installed on Windows 10/11)
- **macOS**: Xcode Command Line Tools (`xcode-select --install`)

### Run Tests & Build Release Binary

```bash
cd app

# Run Rust unit tests
cargo test --lib

# Build optimized release binary
cargo build --release
```

Output binary:
- **Windows**: `app/target/release/TODOT.exe`
- **macOS**: `app/target/release/TODOT` (or bundle via `cargo tauri build`)

**Prebuilt binaries**: get them from the [Releases page](https://github.com/Astroline-kamu/TODOT-/releases/latest). For changes not released yet, every push to `main` is also tested and built on GitHub: open the latest run on the [Actions page](https://github.com/Astroline-kamu/TODOT-/actions/workflows/build.yml) and download at the bottom (GitHub sign-in required, kept for 30 days):
- **Windows**: `TODOT.exe`, runs as is, no installation needed.
- **macOS**: open the `.dmg` and drag TODOT to Applications. Universal (Apple silicon and Intel). It is not signed with an Apple developer certificate, so macOS blocks the first launch: go to System Settings → Privacy & Security and choose Open Anyway.

> **Tip**: Install [LXGW WenKai](https://github.com/lxgw/LxgwWenKai) and `LXGW WenKai Mono` for the intended typography (gracefully falls back to system fonts if unavailable).

---

## License

Released under the [MIT License](LICENSE).
