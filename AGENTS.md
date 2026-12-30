# AGENTS.md — TODOT Engineering Guide & Mandatory Baselines

This document defines the architecture, conventions, and **non-negotiable engineering baselines** for **TODOT** (`rust-todo`), a cross-platform always-on-desktop Todo application built with Rust (Tauri v2) + SQLite. Every agent or developer adding features or refactors to this repository MUST follow these rules.

---

## 1. Repository Layout

- `app/` — Primary Rust + Tauri v2 desktop application (`TODOT.exe` on Windows, `TODOT.app` on macOS).
  - `src/main.rs` — Binary entry point (`todot_desktop_lib::run()`).
  - `src/lib.rs` — Tauri app builder, window lifecycle, system tray, and IPC command registration.
  - `src/instance.rs` — OS-level single-instance lock & existing-window activation (**P0 baseline**).
  - `src/autostart.rs` — Cross-platform login auto-start (`HKCU\...\Run` on Windows, `LaunchAgents` on macOS) (**P0 baseline**).
  - `src/models.rs` — Serde data models (`camelCase` JSON over Tauri IPC).
  - `src/storage.rs` — SQLite WAL database, migrations, incremental CRUD, daily retention (`daily_logs`, `item_events`), draft/attachment storage, daily `.txt` export. `storage/note_images.rs` keeps the notepad's pictures: a `note_images` row per picture, files in their own `note_images/` folder (older versions clean up unknown files in `images/` on launch, so never move them there). A page's text and its pictures are saved in one transaction, because a picture is placed by line number; a picture missing from a save is soft-deleted, one listed again comes back, and the next launch clears what stayed deleted.
  - `src/hotkey.rs` — Native global hotkey listener (Win32 `RegisterHotKey`, macOS Carbon `RegisterEventHotKey`) with two slots: quick input (`Ctrl+Space`) and bringing TODOT up / putting it away (`Ctrl+Shift+Space`).
  - `src/spotlight.rs` — Centered quick-add Spotlight popup (`quick-add` window, solid high-contrast surface, persistent drafts).
  - `src/screen.rs` — macOS only: puts the popup and the reminder on the screen that has keyboard focus, and keeps every window visible on all Spaces and over other apps' full-screen Spaces. Window positions are saved in points through it (`top_left` / `put_top_left`), because physical pixels do not survive moving between screens with different scaling. Create new floating windows through `screen::build_floating`: macOS decides that at creation time.
  - `src/dock.rs` — Screen-edge auto-snap and smooth retract/hover-expand engine coordinator.
  - `src/edge.rs` — macOS: a docked list tucks into a small mark (`ui/mark.*`, window `edge-mark`) that follows the pointer from screen to screen and opens the list flush against the edge where it is touched. While tucked away, the mark can be dragged along the left, right and top edges, skipping the seam between two monitors; list and mark share one `along` ratio (`dockAlong`), and the mark hides while the list is open so no empty strip separates the list from the screen edge. Keep the mark still: tucked away, TODOT should cost almost nothing.
  - `src/edge_win.rs` — Windows: parity implementation of the `edge-mark` handle (`ui/mark.*`) using Win32 `rcWork` + Per-Monitor DPI + `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, click-through unless the cursor is on it (that is when it can be dragged, same rules as `edge.rs`), following the cursor across displays and gliding the main window open on hover. Main window uses `skipTaskbar` + `WS_EX_TOOLWINDOW` so Windows keeps TODOT in the system tray without occupying a taskbar button.
  - `src/overlay.rs` — The transparent window that covers a whole screen, shared by the reminder and the picture viewer: built once, then hidden and reused.
  - `src/alert.rs` — Background overdue watcher and full-screen transparent ink reminder (`alert-overlay` window).
  - `src/viewer.rs` — The full-screen picture viewer (`image-viewer` window, `ui/viewer.*`). Every picture in the app opens in it, through `store.viewImage()` or the `open_image_viewer` command; never add another preview. It gives focus back to the window that opened it, and while it is open a docked list stays out and the popup does not hide.
  - `src/clipboard.rs` — Native clipboard reader for screenshots (`PNG`/`CF_DIB`) and copied Explorer/Finder files (`CF_HDROP`/`NSPasteboard`).
  - `ui/` — Vanilla HTML/CSS/JS frontend (`index.html`, `styles.css`, `ink.css` / `ink.js` / `ink-live.js` / `ink/` for the ink-wash scene, textures, one-off motion and the always-moving parts, `backend.js`, `app.js`, `timepicker.js`, `quickparse.js`, `quickmath.js` for the quick-add popup's easter egg (a formula in the title gets its answer above it; never saved, and deliberately left out of the interface, README and release notes), `keys.js` for the list of customizable shortcuts, their defaults and clash checks (global ids and defaults must match `HotkeySlot`; a new fixed key in the notepad also goes into its `FIXED` table), `update.js` for asking GitHub which release is the latest, `notetext.js` for list editing and per-page undo in the notepad, `notemark.js` for reading Markdown, `codetint.js` for colouring code blocks (hand-written, no highlighter library; add a language to its `LANGS` table), `noteeditor.js` for drawing it while you type, `notelayer.js` for the pictures floating over a page and `notepics.js` for turning them into Markdown links and back, `vendor/` for CodeMirror 6, `spotlight.*`, `alert.*`, `viewer.*` with its zoom arithmetic in `camera.js`).
  - `ui-tests/` — Plain-JS tests for UI logic (`node ui-tests/quickparse.test.js`, `node ui-tests/keys.test.js`, `node ui-tests/notetext.test.js`, `node ui-tests/notemark.test.js`, `node ui-tests/codetint.test.js`, `node ui-tests/notepics.test.js`, `node ui-tests/camera.test.js`, `node ui-tests/update.test.js` and `node ui-tests/quickmath.test.js` from `app/`).
  - `scripts/vendor-codemirror.py` — Rebuilds `ui/vendor/codemirror.js`, the only third-party code in the UI: pinned npm packages, checksum-verified, joined into one plain script (no bundler, no Node). Never edit the output by hand; change the pinned versions and rerun `python3 -I scripts/vendor-codemirror.py` from `app/`.
- `prototype/` — Legacy standalone HTML prototype (keep intact as reference; active product work targets `app/`).

---

## 2. Mandatory P0 Engineering Baselines (基本要求)

All changes MUST uphold these three foundational requirements:

### 2.1 Single-Instance Protection (防双开)
- Before opening SQLite (`TodoStorage::init()`), registering global hotkeys, or building Tauri windows, `run()` MUST acquire the OS single-instance lock (`instance::acquire_single_instance()`).
- If another TODOT instance is already running:
  - Signal the existing instance to restore, un-dock (if retracted at a screen edge), show (if hidden in system tray), and focus its `"main"` window.
  - Exit cleanly (`return`) immediately without touching `todot.db` or competing for the global shortcuts.
- The single-instance guard MUST remain alive for the entire lifetime of `app.run(...)`.

### 2.2 Cross-Platform Login Auto-Start (开机自启动)
- TODOT is an always-on-desktop utility and MUST provide a real OS-backed `开机自动启动` toggle in Settings (`get_autostart_status` / `set_autostart`).
  - **Windows**: `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` value `TODOT` pointing to the quoted `current_exe()` path (direct `advapi32.dll` FFI, zero extra crates).
  - **macOS**: `~/Library/LaunchAgents/com.todot.desktop.plist` (`RunAtLoad = true`).
- Always read truth directly from the OS registry/LaunchAgent so UI stays consistent if the user toggles startup in Task Manager / Login Items.
- If auto-start is enabled at launch (outside `cargo test`), silently refresh the stored executable path if the binary was moved.

### 2.3 Debounced Editing & Incremental SQLite Writes (编辑防抖与增量持久化)
- **Frontend Debounce + Guaranteed Flush**:
  - Every high-frequency text input (`detailTitle`, `detailNotes`, `mainDraft`, `spotlight` draft, `tag_notes` editor, or any future inline editor) MUST debounce backend IPC writes (`140–250ms`) rather than firing on every keystroke.
  - Pending debounced edits MUST flush immediately on `blur`, switching items/tabs/views, submitting/deleting the active item, `visibilitychange (hidden)`, and `beforeunload`.
- **Backend Incremental SQLite Mutations**:
  - Single-record edits (`update_item`, `toggle_done`, `toggle_important`, `snooze_item`, `tag_notes`, single settings keys) MUST execute targeted SQL (`UPDATE ... WHERE id = ?`) instead of calling full-database rewrite `save_state_to_db()`.
  - Only recompute `daily_logs` when date/completion/due state actually changes (`done` or `due_at` mutated), NOT on title/notes/important edits.
  - Reserve full-state rewrite `save_state_to_db()` strictly for initial seeding, directory migration, and full-snapshot `undo()` (which brings back items only: settings such as pin, theme and window size stay as they are now).
  - Never lose data on shutdown: keep SQLite WAL enabled, preserve soft-deleted rows (`deleted_at`) & event telemetry (`item_events`), and execute `PRAGMA wal_checkpoint(TRUNCATE)` on clean exit (`RunEvent::Exit` and tray Quit).

---

## 3. Aesthetic, UX & Cross-Platform Conventions

- **Design Language**: 水墨 (ink wash on paper) — calm, compact, zero visual bloat.
  - 墨分五色: each region gets its own frosting, wetter = blurrier and lighter, drier = crisper and darker — 清 (header, done) → 淡 (normal items) → 重 (important, carried over) → 浓 (input box) → 焦 (footer, text, lines). Use the `--mist-*` / `--wash-*` tokens in `styles.css`, never one-off blur or colour values.
  - Text must stay readable on an ordinary 1x screen: nothing below 11px, brush text (`--font-brush`) not below 14px and thickened with `--brush-bold`, small text at least 4.5:1 against its wash. Do not set `-webkit-font-smoothing: antialiased`; it thins the strokes.
  - Ink is the ground; colour marks only what deserves a look, one meaning per pigment: cinnabar `--signal` (important, overdue, the seal in the header), gamboge `--gold` (due within two hours), azurite `--accent` (headings, due later today, anything clickable), malachite `--done` (finished). Use the `-ink` variant when it colours text; the plain one is for shapes. The scene itself stays ink. `spotlight.css`, `alert.css`, `mark.css` and `viewer.css` keep their own copies of these values: change them together.
  - `dueHeat` in `app.js` alone decides how close a task is to due; the card's time, stroke and lantern all follow its `--hue`.
  - In the notepad, colour comes only from standard Markdown structure (headings, list markers, links, code) and from what the user colours by hand. Never guess meaning from plain text: headings, lead words and unsettled bits were guessed in 0.3.4 and felt intrusive.
  - Hand-applied colour is stored in the text as `[字]{红}` / `{绿}` / `{蓝}` (`tint` in `notemark.js`). `tint` may only add or remove those marks, never touch another character; the test checks this on ten thousand random edits. Exports turn the marks into `<font color="red">`, and pasting that back restores them.
  - Code blocks have their own `--code-*` colours, drawn from the same pigments; cinnabar appears there only on removed lines in a diff. No pattern in `codetint.js` may backtrack over a long run: the test feeds it twenty thousand awkward characters.
  - Motion answers what the user did (drop = new, stroke = done, seal = important, wash = deleted) and must respect `prefers-reduced-motion`.
  - Only the scene moves by itself (`ink-live.js`: the hills sliding left without end, nearer layers faster; two layers of ripples on the water; mist; the rower on each item's time line; passing geese), drawn at 12 frames a second, 4 when nobody is at the window (the frame rate may change, the speed must not: slow and constant), and stopped whenever the list is not visible. Measure CPU before adding anything that moves continuously. Each hill image is a scroll whose left and right ends join; the four lengths differ (`--w` in `ink.css`, repeated in `ink-live.js`) so the same view rarely comes round. Replace one only with another seamless image. `spotlight.css` and `alert.css` show a still piece of the same scrolls.
  - While the window is being resized, the scene's size and its offset must change in the same frame, and nothing large may be redrawn per step: `fit` (`ink-live.js`) stretches the painted layers and `settle` redraws them once the drag pauses, landing on exactly the same spot. On Windows the acrylic is swapped for a solid ground while an edge is dragged and rebuilt on release (`hold_glass` / `release_glass` in `lib.rs`); never rebuild it per step.
- **One view, one window**: maximize, pin, collapse and resize change the window, never the interface.
  - Each window action has one function in `lib.rs` (`pin_window`, `resize_window`, `shade_window`, `fill_screen`). Change settings through `change_settings`, which touches only what differs: pinning never resizes, changing theme never moves the window.
  - `fill_screen` is the only way in and out of maximized, and `ManagedDock` holds the only flag for it. Never save the window's place or size while it is set.
  - Layout follows the window's width (`--column`), not its state. Size textures and strokes that span a card or the window in percentages, never in the pixels of the small window. `.is-maximized` may only swap the button icon and switch off what cannot be done then (dragging, corner resize).
- **Pictures in the notepad are objects, not text**: each hangs on a line (`pos`) with an offset and a width, and follows that line as text is added above it. Never write them into the page's text; they become Markdown links only on copy and export (`notepics.js`). Anything that changes a page goes through `step` / `change` in `noteeditor.js`, so text and pictures share one undo.
- **TODOT makes one network request and no other**: once a day `update.js` asks GitHub for the latest release number, sending nothing about the user. A newer one shows a single line above the footer that opens the release page; it never downloads or replaces anything, stays silent when offline, and can be switched off in Settings.
- **Typography**: `LXGW WenKai` (`霞鹜文楷`) for UI/body text, `LXGW WenKai Mono` (`霞鹜文楷等宽`) for timestamps, counters, and telemetry.
- **Themes**: Dual theme via `html[data-theme]`: `ceramic` = 宣纸 (light), `graphite` = 夜墨 (dark, mountains inverted like a rubbing). The stored values keep their original names so existing databases stay valid. Every new view or component MUST support both themes cleanly.
- **Time UX**:
  - Always use the built-in 24-hour `TodotTimePicker` (`ui/timepicker.js`) — **NEVER** reintroduce native `<input type="datetime-local">`. The edit page uses its `simple` mode, one part at a time via `showSection`.
  - Default due time is `17:30` today, automatically rolling to **tomorrow `17:30`** once local time reaches or passes `17:30`.
- **Cross-Platform Hygiene**:
  - Gate all Win32 / macOS APIs cleanly behind `#[cfg(target_os = "windows")]` and `#[cfg(target_os = "macos")]` with safe fallbacks for non-Windows/macOS targets.
  - Prefer lightweight OS FFI / `std` over adding heavy Cargo crates.
  - Any new secondary Tauri window MUST be added to `app/capabilities/default.json` `"windows"` and handled explicitly in `on_window_event` (never let secondary window `Moved`/`Resized`/`CloseRequested` interfere with `"main"`).

---

## 4. Build, Test & Git Workflow

- **Rust MSRV / Lockfile Constraint**:
  - Local toolchain is `rustc 1.95.0` (`rust-version = "1.95"` in `app/Cargo.toml`).
  - **NEVER delete `app/Cargo.lock`** or upgrade `cargo-platform` to `0.3.5` (requires `rustc 1.97`; `Cargo.lock` pins `0.3.2`).
- **Pre-Build Checklist on Windows**:
  1. Validate modified JS files (`node --check`) and verify every `$('id')` matches an `id="..."` in its HTML file.
  2. Stop any running `TODOT.exe` before building release (`Stop-Process -Name 'TODOT' -Force -ErrorAction SilentlyContinue`) to avoid MSVC linker `Access is denied (os error 5)`.
  3. Run `cargo test --lib` (must pass with **0 errors and 0 warnings**).
  4. Run `cargo build --release` in `app/` and verify `app/target/release/TODOT.exe`.
- **CI**: `.github/workflows/build.yml` runs the UI test files and the Rust tests on Windows and macOS, then builds `TODOT.exe` and a universal `TODOT.dmg` (ad-hoc signed, no Apple certificate), for every push to `main` that touches `app/`. Pushing a `v*` tag also publishes a GitHub release: bump the version in `app/tauri.conf.json` and `app/Cargo.toml` (they must match the tag) and rewrite `.github/release-notes.md` first.
- **Local Git Discipline**:
  - Repository root is the project root (`main` branch).
  - Commit each completed feature/optimization as a focused, buildable commit using Conventional Commits (`feat(...)`, `fix(...)`, `perf(...)`, `docs(...)`, `chore(...)`).
  - Never commit `app/target/`, `app/gen/schemas/`, or local `*.db` runtime files.
  - When multiple agents/lines work in parallel in the same workspace, inspect `git status` / `git diff` before editing shared files and stage only your own intended changes.
