use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::{Datelike, Duration, Local, NaiveDateTime, Timelike, Weekday};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

mod note_images;

use crate::clipboard::{guess_mime_from_ext, is_image_mime_or_ext};
use crate::models::{
    AppSettings, AppStateData, BackupResult, DailySummary, DraftAttachment, FileAttachment,
    ImageAttachment, PendingAttachmentInput, QuickDraft, ReviewAnalytics, ReviewDayPoint,
    NoteImagePlace, StorageInfo, SwitchDirResult, TagNote, TagNotesPayload, TodoItem, UndoResult, UpdateItemPatch,
    UpdateSettingsPatch,
};

const DB_FILENAME: &str = "todot.db";
const MAX_UNDO_STEPS: usize = 15;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapConfig {
    db_dir: Option<String>,
}

pub struct TodoStorage {
    bootstrap_file: PathBuf,
    data_dir: PathBuf,
    db_file: PathBuf,
    images_dir: PathBuf,
    files_dir: PathBuf,
    drafts_dir: PathBuf,
    conn: Connection,
    state: AppStateData,
    undo_stack: VecDeque<AppStateData>,
    last_backup_dir: Option<PathBuf>,
}

fn platform_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macOS"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "Linux"
    }
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let d_drive = PathBuf::from(r"D:\");
        if d_drive.exists() {
            return d_drive.join("TODOT");
        }
        dirs::data_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("TODOT")
    }
    #[cfg(target_os = "macos")]
    {
        dirs::document_dir()
            .or_else(dirs::data_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("TODOT")
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        dirs::data_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("TODOT")
    }
}

fn bootstrap_config_path() -> PathBuf {
    let cfg_root = dirs::config_dir()
        .or_else(dirs::data_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    cfg_root.join("TODOT").join("bootstrap.json")
}

fn expand_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(trimmed)
}

fn read_bootstrap_dir(bootstrap_file: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(bootstrap_file).ok()?;
    let cfg = serde_json::from_str::<BootstrapConfig>(&raw).ok()?;
    let dir_str = cfg.db_dir?;
    let trimmed = dir_str.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(expand_user_path(trimmed))
}

fn write_bootstrap_dir(bootstrap_file: &Path, dir: Option<&Path>) -> Result<(), String> {
    if let Some(parent) = bootstrap_file.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录: {}", e))?;
    }
    let cfg = BootstrapConfig {
        db_dir: dir.map(|p| p.display().to_string()),
    };
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    fs::write(bootstrap_file, json).map_err(|e| format!("保存数据库路径配置失败: {}", e))
}

fn now_local_str() -> String {
    Local::now().format("%Y-%m-%dT%H:%M").to_string()
}

fn today_date_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn date_part(dt: &str) -> String {
    dt.get(0..10).unwrap_or("").to_string()
}

fn day_at_str(days_offset: i64, hour: u32, min: u32) -> String {
    let d = Local::now() + Duration::days(days_offset);
    format!("{}T{:02}:{:02}", d.format("%Y-%m-%d"), hour, min)
}

fn default_due_for_datetime(now: NaiveDateTime) -> String {
    let passed = now.hour() > 17 || (now.hour() == 17 && now.minute() >= 30);
    let target_date = if passed {
        now.date() + Duration::days(1)
    } else {
        now.date()
    };
    format!("{}T17:30", target_date.format("%Y-%m-%d"))
}

fn default_due_str() -> String {
    default_due_for_datetime(Local::now().naive_local())
}

fn normalize_recurrence(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "daily" => "daily",
        "weekdays" => "weekdays",
        "weekly" => "weekly",
        _ => "",
    }
}

fn compute_next_recurrence_due(
    current_due: &str,
    recurrence: &str,
    now: NaiveDateTime,
) -> Option<String> {
    let rec = normalize_recurrence(recurrence);
    if rec.is_empty() {
        return None;
    }
    let due_dt = NaiveDateTime::parse_from_str(current_due.trim(), "%Y-%m-%dT%H:%M")
        .ok()
        .unwrap_or_else(|| {
            now.date()
                .and_hms_opt(17, 30, 0)
                .unwrap_or(now)
        });
    let hh = due_dt.hour();
    let mm = due_dt.minute();

    let next_date = match rec {
        "daily" => std::cmp::max(due_dt.date(), now.date()) + Duration::days(1),
        "weekdays" => {
            let mut d = std::cmp::max(due_dt.date(), now.date()) + Duration::days(1);
            while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
                d += Duration::days(1);
            }
            d
        }
        "weekly" => {
            let mut d = due_dt.date() + Duration::days(7);
            while d <= now.date() {
                d += Duration::days(7);
            }
            d
        }
        _ => return None,
    };

    let next_dt = next_date
        .and_hms_opt(hh, mm, 0)
        .unwrap_or_else(|| next_date.and_hms_opt(17, 30, 0).unwrap());
    Some(next_dt.format("%Y-%m-%dT%H:%M").to_string())
}

fn new_id(prefix: &str) -> String {
    let raw = Uuid::new_v4().simple().to_string();
    format!("{}_{}", prefix, &raw[..10])
}

fn ext_from_name_or_mime(name: &str, mime: &str) -> String {
    if let Some(ext) = Path::new(name).extension().and_then(|e| e.to_str()) {
        let clean: String = ext
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(10)
            .collect();
        if !clean.is_empty() {
            return clean.to_ascii_lowercase();
        }
    }
    match mime.to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "image/bmp" => "bmp",
        "image/jpeg" => "jpg",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        "text/markdown" => "md",
        _ => "bin",
    }
    .to_string()
}

fn create_seed_state() -> AppStateData {
    let now_str = now_local_str();
    let today = today_date_str();
    let d1_create = day_at_str(-1, 10, 15);
    let d1_due = day_at_str(-1, 17, 30);
    let d1_done = day_at_str(-1, 16, 40);
    let d2_create = day_at_str(-2, 14, 20);
    let d2_due = day_at_str(-1, 17, 30);
    let def_due = default_due_str();

    let items = vec![
        TodoItem {
            id: new_id("t"),
            text: "历史遗留示例：补全接口压测报告并归档".to_string(),
            notes: "这是一条前天创建但尚未完成的遗留任务，每天会自动展示在顶部「遗留未完成」区块，直到勾选完成。".to_string(),
            verify_note: String::new(),
            created_at: d2_create.clone(),
            created_date: date_part(&d2_create),
            started_at: d2_create.clone(),
            initial_due_at: d2_due.clone(),
            due_at: d2_due,
            completed_at: String::new(),
            completed_date: String::new(),
            deleted_at: String::new(),
            images: vec![],
            files: vec![],
            done: false,
            important: true,
            order: 0,
            recurrence: String::new(),
            recurrence_spawned_id: String::new(),
        },
        TodoItem {
            id: new_id("t"),
            text: "欢迎使用 TODOT 桌面清单".to_string(),
            notes: "支持在主输入框或明细页直接 Ctrl+V / Cmd+V 粘贴剪贴板里的截图和本地文件。".to_string(),
            verify_note: String::new(),
            created_at: now_str.clone(),
            created_date: today.clone(),
            started_at: now_str.clone(),
            initial_due_at: def_due.clone(),
            due_at: def_due.clone(),
            completed_at: String::new(),
            completed_date: String::new(),
            deleted_at: String::new(),
            images: vec![],
            files: vec![],
            done: false,
            important: false,
            order: 1,
            recurrence: String::new(),
            recurrence_spawned_id: String::new(),
        },
        TodoItem {
            id: new_id("t"),
            text: "下班顺路买牛奶和咖啡豆".to_string(),
            notes: String::new(),
            verify_note: String::new(),
            created_at: now_str.clone(),
            created_date: today.clone(),
            started_at: now_str.clone(),
            initial_due_at: def_due.clone(),
            due_at: def_due,
            completed_at: String::new(),
            completed_date: String::new(),
            deleted_at: String::new(),
            images: vec![],
            files: vec![],
            done: false,
            important: false,
            order: 2,
            recurrence: String::new(),
            recurrence_spawned_id: String::new(),
        },
        TodoItem {
            id: new_id("t"),
            text: "昨日已完成示例：核对本地 SQLite 存储结构".to_string(),
            notes: "可在底部「历史」页面按天回看每一天的创建、完成与遗留统计。".to_string(),
            verify_note: "已核对 WAL 模式与历史日志表，重启读写正常。".to_string(),
            created_at: d1_create.clone(),
            created_date: date_part(&d1_create),
            started_at: d1_create.clone(),
            initial_due_at: d1_due.clone(),
            due_at: d1_due,
            completed_at: d1_done.clone(),
            completed_date: date_part(&d1_done),
            deleted_at: String::new(),
            images: vec![],
            files: vec![],
            done: true,
            important: false,
            order: 3,
            recurrence: String::new(),
            recurrence_spawned_id: String::new(),
        },
    ];

    AppStateData {
        items,
        daily_logs: Vec::new(),
        settings: AppSettings::default(),
    }
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({})", table))
        .map_err(|e| e.to_string())?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?;
    for col in cols {
        if col.map_err(|e| e.to_string())? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn open_and_init_db(db_file: &Path) -> Result<Connection, String> {
    let conn = Connection::open(db_file)
        .map_err(|e| format!("打开 SQLite 数据库失败 ({}): {}", db_file.display(), e))?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS items (
            id                    TEXT PRIMARY KEY,
            text                  TEXT NOT NULL,
            notes                 TEXT NOT NULL DEFAULT '',
            verify_note           TEXT NOT NULL DEFAULT '',
            started_at            TEXT NOT NULL DEFAULT '',
            initial_due_at        TEXT NOT NULL DEFAULT '',
            due_at                TEXT NOT NULL DEFAULT '',
            created_at            TEXT NOT NULL,
            created_date          TEXT NOT NULL DEFAULT '',
            completed_at          TEXT NOT NULL DEFAULT '',
            completed_date        TEXT NOT NULL DEFAULT '',
            deleted_at            TEXT NOT NULL DEFAULT '',
            done                  INTEGER NOT NULL DEFAULT 0,
            important             INTEGER NOT NULL DEFAULT 0,
            sort_order            INTEGER NOT NULL DEFAULT 0,
            recurrence            TEXT NOT NULL DEFAULT '',
            recurrence_spawned_id TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS item_images (
            id         TEXT PRIMARY KEY,
            item_id    TEXT NOT NULL,
            name       TEXT NOT NULL,
            file_name  TEXT NOT NULL,
            mime       TEXT NOT NULL,
            added_at   TEXT NOT NULL,
            FOREIGN KEY (item_id) REFERENCES items(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS item_files (
            id         TEXT PRIMARY KEY,
            item_id    TEXT NOT NULL,
            name       TEXT NOT NULL,
            file_name  TEXT NOT NULL,
            mime       TEXT NOT NULL,
            size_bytes INTEGER NOT NULL DEFAULT 0,
            added_at   TEXT NOT NULL,
            FOREIGN KEY (item_id) REFERENCES items(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS settings (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS daily_logs (
            log_date        TEXT PRIMARY KEY,
            created_count   INTEGER NOT NULL DEFAULT 0,
            completed_count INTEGER NOT NULL DEFAULT 0,
            carryover_count INTEGER NOT NULL DEFAULT 0,
            overdue_count   INTEGER NOT NULL DEFAULT 0,
            pending_count   INTEGER NOT NULL DEFAULT 0,
            updated_at      TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS item_events (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            item_id    TEXT NOT NULL,
            event_type TEXT NOT NULL,
            event_date TEXT NOT NULL,
            event_at   TEXT NOT NULL,
            payload    TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS tag_notes (
            id         TEXT PRIMARY KEY,
            name       TEXT NOT NULL,
            content    TEXT NOT NULL DEFAULT '',
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            deleted_at TEXT NOT NULL DEFAULT ''
        );
        ",
    )
    .map_err(|e| format!("初始化 SQLite 表结构失败: {}", e))?;
    conn.execute_batch(note_images::SCHEMA)
        .map_err(|e| format!("初始化记事本图片表失败: {}", e))?;

    for (col, ddl) in [
        (
            "created_date",
            "ALTER TABLE items ADD COLUMN created_date TEXT NOT NULL DEFAULT ''",
        ),
        (
            "completed_at",
            "ALTER TABLE items ADD COLUMN completed_at TEXT NOT NULL DEFAULT ''",
        ),
        (
            "completed_date",
            "ALTER TABLE items ADD COLUMN completed_date TEXT NOT NULL DEFAULT ''",
        ),
        (
            "deleted_at",
            "ALTER TABLE items ADD COLUMN deleted_at TEXT NOT NULL DEFAULT ''",
        ),
        (
            "recurrence",
            "ALTER TABLE items ADD COLUMN recurrence TEXT NOT NULL DEFAULT ''",
        ),
        (
            "recurrence_spawned_id",
            "ALTER TABLE items ADD COLUMN recurrence_spawned_id TEXT NOT NULL DEFAULT ''",
        ),
        (
            "verify_note",
            "ALTER TABLE items ADD COLUMN verify_note TEXT NOT NULL DEFAULT ''",
        ),
        (
            "started_at",
            "ALTER TABLE items ADD COLUMN started_at TEXT NOT NULL DEFAULT ''",
        ),
        (
            "initial_due_at",
            "ALTER TABLE items ADD COLUMN initial_due_at TEXT NOT NULL DEFAULT ''",
        ),
    ] {
        if !table_has_column(&conn, "items", col)? {
            conn.execute(ddl, [])
                .map_err(|e| format!("升级字段 {} 失败: {}", col, e))?;
        }
    }

    conn.execute_batch(
        "
        UPDATE items SET created_date = substr(created_at, 1, 10) WHERE created_date = '' AND length(created_at) >= 10;
        UPDATE items SET started_at = created_at WHERE started_at = '' AND created_at != '';
        UPDATE items
        SET initial_due_at = (
            SELECT e.payload
            FROM item_events e
            WHERE e.item_id = items.id
              AND e.event_type IN ('created', 'recurrence_spawned')
              AND length(e.payload) >= 16
              AND e.payload LIKE '____-__-__T__:__%'
            ORDER BY e.id ASC
            LIMIT 1
        )
        WHERE initial_due_at = ''
          AND EXISTS (
            SELECT 1
            FROM item_events e
            WHERE e.item_id = items.id
              AND e.event_type IN ('created', 'recurrence_spawned')
              AND length(e.payload) >= 16
              AND e.payload LIKE '____-__-__T__:__%'
          );
        UPDATE items SET initial_due_at = due_at WHERE initial_due_at = '' AND due_at != '';
        UPDATE items SET completed_at = created_at WHERE done = 1 AND completed_at = '';
        UPDATE items SET completed_date = substr(completed_at, 1, 10) WHERE done = 1 AND completed_date = '' AND length(completed_at) >= 10;
        CREATE INDEX IF NOT EXISTS idx_items_created_date ON items(created_date);
        CREATE INDEX IF NOT EXISTS idx_items_completed_date ON items(completed_date);
        CREATE INDEX IF NOT EXISTS idx_events_date ON item_events(event_date);
        ",
    )
    .map_err(|e| format!("回填历史日期索引失败: {}", e))?;

    Ok(conn)
}

fn db_is_empty(conn: &Connection) -> Result<bool, String> {
    let item_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM items", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let set_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM settings", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    Ok(item_count == 0 && set_count == 0)
}

fn append_event(conn: &Connection, item_id: &str, event_type: &str, payload: &str) {
    let now = now_local_str();
    let d = today_date_str();
    let _ = conn.execute(
        "INSERT INTO item_events (item_id, event_type, event_date, event_at, payload)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![item_id, event_type, d, now, payload],
    );
}

fn sync_daily_logs(conn: &Connection, items: &[TodoItem]) -> Result<Vec<DailySummary>, String> {
    let today = today_date_str();
    let now_str = now_local_str();

    let mut dates: BTreeSet<String> = BTreeSet::new();
    dates.insert(today.clone());

    {
        let mut stmt = conn
            .prepare("SELECT log_date FROM daily_logs")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows {
            let d = r.map_err(|e| e.to_string())?;
            if !d.is_empty() {
                dates.insert(d);
            }
        }
    }

    let valid_items: Vec<&TodoItem> = items.iter().filter(|x| x.deleted_at.is_empty()).collect();
    for it in &valid_items {
        if !it.created_date.is_empty() {
            dates.insert(it.created_date.clone());
        }
        if !it.completed_date.is_empty() {
            dates.insert(it.completed_date.clone());
        }
    }

    let mut summaries = Vec::new();
    let mut upsert = conn
        .prepare(
            "INSERT INTO daily_logs (log_date, created_count, completed_count, carryover_count, overdue_count, pending_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(log_date) DO UPDATE SET
               created_count = excluded.created_count,
               completed_count = excluded.completed_count,
               carryover_count = excluded.carryover_count,
               overdue_count = excluded.overdue_count,
               pending_count = excluded.pending_count,
               updated_at = excluded.updated_at",
        )
        .map_err(|e| e.to_string())?;

    for d in dates.iter().rev() {
        let created_count = valid_items.iter().filter(|it| it.created_date == *d).count();
        let completed_count = valid_items
            .iter()
            .filter(|it| it.done && it.completed_date == *d)
            .count();
        let carryover_count = valid_items
            .iter()
            .filter(|it| {
                !it.created_date.is_empty()
                    && it.created_date < *d
                    && (!it.done || it.completed_date >= *d)
            })
            .count();
        let pending_count = valid_items
            .iter()
            .filter(|it| {
                !it.created_date.is_empty()
                    && it.created_date <= *d
                    && (!it.done || it.completed_date > *d)
            })
            .count();
        let overdue_count = valid_items
            .iter()
            .filter(|it| {
                !it.created_date.is_empty()
                    && it.created_date <= *d
                    && (!it.done || it.completed_date > *d)
                    && !it.due_at.is_empty()
                    && if *d == today {
                        it.due_at < now_str
                    } else {
                        date_part(&it.due_at) < *d
                    }
            })
            .count();

        upsert
            .execute(params![
                d,
                created_count as i64,
                completed_count as i64,
                carryover_count as i64,
                overdue_count as i64,
                pending_count as i64,
                now_str
            ])
            .map_err(|e| e.to_string())?;

        summaries.push(DailySummary {
            date: d.clone(),
            created_count,
            completed_count,
            carryover_count,
            overdue_count,
            pending_count,
            updated_at: now_str.clone(),
        });
    }

    Ok(summaries)
}

fn load_state_from_db(conn: &Connection) -> Result<AppStateData, String> {
    let mut img_map: HashMap<String, Vec<ImageAttachment>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, item_id, name, file_name, mime, added_at FROM item_images ORDER BY rowid ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(1)?,
                    ImageAttachment {
                        id: row.get(0)?,
                        name: row.get(2)?,
                        file_name: row.get(3)?,
                        mime: row.get(4)?,
                        added_at: row.get(5)?,
                    },
                ))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (item_id, att) = r.map_err(|e| e.to_string())?;
            img_map.entry(item_id).or_default().push(att);
        }
    }

    let mut file_map: HashMap<String, Vec<FileAttachment>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, item_id, name, file_name, mime, size_bytes, added_at FROM item_files ORDER BY rowid ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(1)?,
                    FileAttachment {
                        id: row.get(0)?,
                        name: row.get(2)?,
                        file_name: row.get(3)?,
                        mime: row.get(4)?,
                        size_bytes: row.get::<_, i64>(5)?.max(0) as u64,
                        added_at: row.get(6)?,
                    },
                ))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (item_id, att) = r.map_err(|e| e.to_string())?;
            file_map.entry(item_id).or_default().push(att);
        }
    }

    let mut items = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, text, notes, due_at, created_at, created_date, completed_at, completed_date, deleted_at, done, important, sort_order, recurrence, recurrence_spawned_id, verify_note, started_at, initial_due_at
                 FROM items
                 WHERE deleted_at = ''
                 ORDER BY sort_order ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let due_at: String = row.get(3)?;
                let created_at: String = row.get(4)?;
                let created_date_raw: String = row.get(5)?;
                let completed_at: String = row.get(6)?;
                let completed_date_raw: String = row.get(7)?;
                let rec_raw: String = row.get(12)?;
                let started_at_raw: String = row.get(15)?;
                let initial_due_raw: String = row.get(16)?;
                Ok(TodoItem {
                    id,
                    text: row.get(1)?,
                    notes: row.get(2)?,
                    verify_note: row.get(14)?,
                    started_at: if started_at_raw.is_empty() {
                        created_at.clone()
                    } else {
                        started_at_raw
                    },
                    initial_due_at: if initial_due_raw.is_empty() {
                        due_at.clone()
                    } else {
                        initial_due_raw
                    },
                    due_at,
                    created_date: if created_date_raw.is_empty() {
                        date_part(&created_at)
                    } else {
                        created_date_raw
                    },
                    created_at,
                    completed_date: if completed_date_raw.is_empty() {
                        date_part(&completed_at)
                    } else {
                        completed_date_raw
                    },
                    completed_at,
                    deleted_at: row.get(8)?,
                    images: Vec::new(),
                    files: Vec::new(),
                    done: row.get::<_, i64>(9)? != 0,
                    important: row.get::<_, i64>(10)? != 0,
                    order: row.get(11)?,
                    recurrence: normalize_recurrence(&rec_raw).to_string(),
                    recurrence_spawned_id: row.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let mut item = r.map_err(|e| e.to_string())?;
            if let Some(imgs) = img_map.remove(&item.id) {
                item.images = imgs;
            }
            if let Some(files) = file_map.remove(&item.id) {
                item.files = files;
            }
            items.push(item);
        }
    }

    let mut settings = AppSettings::default();
    let mut hotkey_migrated_ctrl_space = false;
    {
        let mut stmt = conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            let (k, v) = r.map_err(|e| e.to_string())?;
            match k.as_str() {
                "theme" if v == "graphite" || v == "ceramic" => settings.theme = v,
                "alwaysOnTop" => settings.always_on_top = v == "true",
                "translucent" => settings.translucent = v == "true",
                "shaded" => settings.shaded = v == "true",
                "doneCollapsed" => settings.done_collapsed = v == "true",
                "hotkeyEnabled" => settings.hotkey_enabled = v != "false",
                "quickAddHotkey" if !v.trim().is_empty() => settings.quick_add_hotkey = v,
                "summonEnabled" => settings.summon_enabled = v != "false",
                "summonHotkey" if !v.trim().is_empty() => settings.summon_hotkey = v,
                "windowKeys" => settings.window_keys = serde_json::from_str(&v).unwrap_or_default(),
                "hotkeyMigratedCtrlSpace" => hotkey_migrated_ctrl_space = v == "1",
                "overdueAlertEnabled" => settings.overdue_alert_enabled = v != "false",
                "overdueAlertSound" => settings.overdue_alert_sound = v != "false",
                "verifyOnComplete" if matches!(v.as_str(), "all" | "important" | "off") => {
                    settings.verify_on_complete = v;
                }
                "verifyRequired" => settings.verify_required = v == "true",
                "updateCheckEnabled" => settings.update_check_enabled = v != "false",
                "skippedUpdate" => settings.skipped_update = v,
                "edgeDockEnabled" => settings.edge_dock_enabled = v != "false",
                "dockAlong" => settings.dock_along = v.parse().ok().filter(|a| (0.0..=1.0).contains(a)),
                "dockEdge" if matches!(v.as_str(), "none" | "left" | "right" | "top") => {
                    settings.dock_edge = v;
                }
                "windowWidth" => {
                    if let Ok(w) = v.parse::<f64>() {
                        if (300.0..=960.0).contains(&w) {
                            settings.window_width = w;
                        }
                    }
                }
                "windowHeight" => {
                    if let Ok(h) = v.parse::<f64>() {
                        if (320.0..=1200.0).contains(&h) {
                            settings.window_height = h;
                        }
                    }
                }
                "mainDraftText" => settings.main_draft_text = v,
                "windowX" => settings.window_x = v.parse::<i32>().ok(),
                "windowY" => settings.window_y = v.parse::<i32>().ok(),
                "windowPoints" => settings.window_points = v == "true",
                _ => {}
            }
        }
    }

    // 一次性平滑升级旧默认 Alt+T -> 新默认 Ctrl+Space（若用户后续再改则完全尊重用户自定义）
    if !hotkey_migrated_ctrl_space {
        if settings.quick_add_hotkey.eq_ignore_ascii_case("Alt+T") {
            settings.quick_add_hotkey = "Ctrl+Space".to_string();
            let _ = conn.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('quickAddHotkey', 'Ctrl+Space')",
                [],
            );
        }
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('hotkeyMigratedCtrlSpace', '1')",
            [],
        );
    }

    let daily_logs = sync_daily_logs(conn, &items)?;
    Ok(AppStateData {
        items,
        daily_logs,
        settings,
    })
}

fn save_state_to_db(conn: &mut Connection, data: &mut AppStateData) -> Result<(), String> {
    let now_str = now_local_str();
    let tx = conn
        .transaction()
        .map_err(|e| format!("开启事务失败: {}", e))?;

    let active_ids: HashSet<&str> = data.items.iter().map(|i| i.id.as_str()).collect();
    {
        let mut existing_ids = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT id FROM items WHERE deleted_at = ''")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for r in rows {
                existing_ids.push(r.map_err(|e| e.to_string())?);
            }
        }
        let mut mark_del = tx
            .prepare("UPDATE items SET deleted_at = ?1 WHERE id = ?2")
            .map_err(|e| e.to_string())?;
        for old_id in existing_ids {
            if !active_ids.contains(old_id.as_str()) {
                mark_del
                    .execute(params![now_str, old_id])
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    {
        let mut item_stmt = tx
            .prepare(
                "INSERT INTO items (id, text, notes, verify_note, started_at, initial_due_at, due_at, created_at, created_date, completed_at, completed_date, deleted_at, done, important, sort_order, recurrence, recurrence_spawned_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, '', ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(id) DO UPDATE SET
                   text = excluded.text,
                   notes = excluded.notes,
                   verify_note = excluded.verify_note,
                   started_at = excluded.started_at,
                   initial_due_at = excluded.initial_due_at,
                   due_at = excluded.due_at,
                   created_at = excluded.created_at,
                   created_date = excluded.created_date,
                   completed_at = excluded.completed_at,
                   completed_date = excluded.completed_date,
                   deleted_at = '',
                   done = excluded.done,
                   important = excluded.important,
                   sort_order = excluded.sort_order,
                   recurrence = excluded.recurrence,
                   recurrence_spawned_id = excluded.recurrence_spawned_id",
            )
            .map_err(|e| e.to_string())?;

        let mut del_imgs = tx
            .prepare("DELETE FROM item_images WHERE item_id = ?1")
            .map_err(|e| e.to_string())?;
        let mut img_stmt = tx
            .prepare(
                "INSERT INTO item_images (id, item_id, name, file_name, mime, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(|e| e.to_string())?;

        let mut del_files = tx
            .prepare("DELETE FROM item_files WHERE item_id = ?1")
            .map_err(|e| e.to_string())?;
        let mut file_stmt = tx
            .prepare(
                "INSERT INTO item_files (id, item_id, name, file_name, mime, size_bytes, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )
            .map_err(|e| e.to_string())?;

        for item in &mut data.items {
            if item.created_date.is_empty() {
                item.created_date = date_part(&item.created_at);
            }
            if item.started_at.is_empty() {
                item.started_at = item.created_at.clone();
            }
            if item.initial_due_at.is_empty() && !item.due_at.is_empty() {
                item.initial_due_at = item.due_at.clone();
            }
            if item.done && item.completed_at.is_empty() {
                item.completed_at = now_str.clone();
            }
            if !item.done {
                item.completed_at.clear();
                item.completed_date.clear();
            } else if item.completed_date.is_empty() {
                item.completed_date = date_part(&item.completed_at);
            }

            item_stmt
                .execute(params![
                    item.id,
                    item.text,
                    item.notes,
                    item.verify_note,
                    item.started_at,
                    item.initial_due_at,
                    item.due_at,
                    item.created_at,
                    item.created_date,
                    item.completed_at,
                    item.completed_date,
                    if item.done { 1 } else { 0 },
                    if item.important { 1 } else { 0 },
                    item.order,
                    normalize_recurrence(&item.recurrence),
                    item.recurrence_spawned_id,
                ])
                .map_err(|e| e.to_string())?;

            del_imgs
                .execute(params![item.id])
                .map_err(|e| e.to_string())?;
            for img in &item.images {
                img_stmt
                    .execute(params![
                        img.id,
                        item.id,
                        img.name,
                        img.file_name,
                        img.mime,
                        img.added_at,
                    ])
                    .map_err(|e| e.to_string())?;
            }

            del_files
                .execute(params![item.id])
                .map_err(|e| e.to_string())?;
            for f in &item.files {
                file_stmt
                    .execute(params![
                        f.id,
                        item.id,
                        f.name,
                        f.file_name,
                        f.mime,
                        f.size_bytes as i64,
                        f.added_at,
                    ])
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    save_settings_in_tx(&tx, &data.settings)?;
    tx.commit()
        .map_err(|e| format!("提交数据库事务失败: {}", e))?;

    data.daily_logs = sync_daily_logs(conn, &data.items)?;
    Ok(())
}

fn save_settings_in_tx(tx: &rusqlite::Transaction<'_>, s: &AppSettings) -> Result<(), String> {
    let pairs: Vec<(&str, String)> = vec![
        ("theme", s.theme.clone()),
        ("alwaysOnTop", s.always_on_top.to_string()),
        ("translucent", s.translucent.to_string()),
        ("shaded", s.shaded.to_string()),
        ("doneCollapsed", s.done_collapsed.to_string()),
        ("hotkeyEnabled", s.hotkey_enabled.to_string()),
        ("quickAddHotkey", s.quick_add_hotkey.clone()),
        ("summonEnabled", s.summon_enabled.to_string()),
        ("summonHotkey", s.summon_hotkey.clone()),
        (
            "windowKeys",
            serde_json::to_string(&s.window_keys).unwrap_or_default(),
        ),
        ("overdueAlertEnabled", s.overdue_alert_enabled.to_string()),
        ("overdueAlertSound", s.overdue_alert_sound.to_string()),
        ("verifyOnComplete", s.verify_on_complete.clone()),
        ("verifyRequired", s.verify_required.to_string()),
        ("updateCheckEnabled", s.update_check_enabled.to_string()),
        ("skippedUpdate", s.skipped_update.clone()),
        ("edgeDockEnabled", s.edge_dock_enabled.to_string()),
        ("dockEdge", s.dock_edge.clone()),
        (
            "dockAlong",
            s.dock_along.map(|a| a.to_string()).unwrap_or_default(),
        ),
        ("windowWidth", format!("{:.0}", s.window_width)),
        ("windowHeight", format!("{:.0}", s.window_height)),
        ("mainDraftText", s.main_draft_text.clone()),
        ("hotkeyMigratedCtrlSpace", "1".to_string()),
        (
            "windowX",
            s.window_x.map(|v| v.to_string()).unwrap_or_default(),
        ),
        (
            "windowY",
            s.window_y.map(|v| v.to_string()).unwrap_or_default(),
        ),
        ("windowPoints", s.window_points.to_string()),
    ];

    let mut stmt = tx
        .prepare("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)")
        .map_err(|e| e.to_string())?;
    for (k, v) in pairs {
        stmt.execute(params![k, v]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    let ca = fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        ca.to_string_lossy()
            .eq_ignore_ascii_case(&cb.to_string_lossy())
    }
    #[cfg(not(target_os = "windows"))]
    {
        ca == cb
    }
}

fn ensure_subfolders(dir: &Path) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let imgs = dir.join("images");
    let files = dir.join("files");
    let drafts = dir.join("drafts");
    fs::create_dir_all(&imgs).map_err(|e| format!("无法创建图片目录: {}", e))?;
    fs::create_dir_all(&files).map_err(|e| format!("无法创建文件目录: {}", e))?;
    fs::create_dir_all(&drafts).map_err(|e| format!("无法创建草稿目录: {}", e))?;
    Ok((imgs, files, drafts))
}

/// 把一个附件写到 `dst`：给了路径就直接复制，不然解开 dataUrl。返回它的类型和大小
fn write_attachment(input: &PendingAttachmentInput, dst: &Path) -> Result<(String, u64), String> {
    let mut mime = input.mime.trim().to_string();
    if let Some(ref src_str) = input.source_path {
        let src = Path::new(src_str);
        if !src.is_file() {
            return Err(format!("源文件不存在: {}", src_str));
        }
        let size = fs::copy(src, dst).map_err(|e| format!("复制附件文件失败: {}", e))?;
        return Ok((mime, size));
    }
    let Some(ref data_url) = input.data_url else {
        return Err("缺少附件源路径或数据".to_string());
    };
    let (header, b64) = data_url
        .split_once(',')
        .ok_or_else(|| "无效的附件数据格式".to_string())?;
    if let Some(m) = header.strip_prefix("data:").and_then(|s| s.split(';').next()) {
        if !m.is_empty() {
            mime = m.to_string();
        }
    }
    let bytes = BASE64
        .decode(b64.trim())
        .map_err(|e| format!("附件解码失败: {}", e))?;
    fs::write(dst, &bytes).map_err(|e| format!("写入附件文件失败: {}", e))?;
    Ok((mime, bytes.len() as u64))
}

impl TodoStorage {
    pub fn init() -> Result<Self, String> {
        let bootstrap_file = bootstrap_config_path();
        let preferred_dir = read_bootstrap_dir(&bootstrap_file).unwrap_or_else(default_data_dir);

        let (data_dir, images_dir, files_dir, drafts_dir) = match ensure_subfolders(&preferred_dir) {
            Ok((imgs, files, drafts)) => (preferred_dir, imgs, files, drafts),
            Err(_) => {
                let fallback = default_data_dir();
                let (imgs, files, drafts) = ensure_subfolders(&fallback)?;
                (fallback, imgs, files, drafts)
            }
        };

        let db_file = data_dir.join(DB_FILENAME);
        let mut conn = open_and_init_db(&db_file)?;

        let state = if db_is_empty(&conn)? {
            let mut initial = create_seed_state();
            save_state_to_db(&mut conn, &mut initial)?;
            initial
        } else {
            load_state_from_db(&conn)?
        };

        let storage = Self {
            bootstrap_file,
            data_dir,
            db_file,
            images_dir,
            files_dir,
            drafts_dir,
            conn,
            state,
            undo_stack: VecDeque::with_capacity(MAX_UNDO_STEPS),
            last_backup_dir: None,
        };
        storage.cleanup_orphan_attachments();
        storage.sweep_note_images();
        Ok(storage)
    }

    fn cleanup_orphan_attachments(&self) {
        let mut ref_imgs: HashSet<String> = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT file_name FROM item_images") {
            if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                for r in rows.flatten() {
                    ref_imgs.insert(r);
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&self.images_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if !ref_imgs.contains(name) {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }

        let mut ref_files: HashSet<String> = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT file_name FROM item_files") {
            if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                for r in rows.flatten() {
                    ref_files.insert(r);
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&self.files_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if !ref_files.contains(name) {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }

    fn remember_undo(&mut self) {
        self.undo_stack.push_back(self.state.clone());
        while self.undo_stack.len() > MAX_UNDO_STEPS {
            self.undo_stack.pop_front();
        }
    }

    fn persist(&mut self) -> Result<AppStateData, String> {
        save_state_to_db(&mut self.conn, &mut self.state)?;
        Ok(self.state.clone())
    }

    /// 增量更新单条待办主字段（O(1) 主键更新，不重写其他条目、图片表和文件表）
    fn persist_single_item_by_id(
        &mut self,
        id: &str,
        refresh_daily_logs: bool,
    ) -> Result<AppStateData, String> {
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == id) {
            if item.created_date.is_empty() {
                item.created_date = date_part(&item.created_at);
            }
            if item.started_at.is_empty() {
                item.started_at = item.created_at.clone();
            }
            if item.initial_due_at.is_empty() && !item.due_at.is_empty() {
                item.initial_due_at = item.due_at.clone();
            }
            if item.done && item.completed_at.is_empty() {
                item.completed_at = now_local_str();
            }
            if !item.done {
                item.completed_at.clear();
                item.completed_date.clear();
            } else if item.completed_date.is_empty() {
                item.completed_date = date_part(&item.completed_at);
            }

            self.conn
                .execute(
                    "UPDATE items SET
                       text = ?1,
                       notes = ?2,
                       verify_note = ?3,
                       started_at = ?4,
                       initial_due_at = ?5,
                       due_at = ?6,
                       created_at = ?7,
                       created_date = ?8,
                       completed_at = ?9,
                       completed_date = ?10,
                       done = ?11,
                       important = ?12,
                       sort_order = ?13,
                       recurrence = ?14,
                       recurrence_spawned_id = ?15
                     WHERE id = ?16 AND deleted_at = ''",
                    params![
                        item.text,
                        item.notes,
                        item.verify_note,
                        item.started_at,
                        item.initial_due_at,
                        item.due_at,
                        item.created_at,
                        item.created_date,
                        item.completed_at,
                        item.completed_date,
                        if item.done { 1 } else { 0 },
                        if item.important { 1 } else { 0 },
                        item.order,
                        normalize_recurrence(&item.recurrence),
                        item.recurrence_spawned_id,
                        item.id,
                    ],
                )
                .map_err(|e| format!("增量更新待办失败: {}", e))?;
        }
        if refresh_daily_logs {
            self.state.daily_logs = sync_daily_logs(&self.conn, &self.state.items)?;
        }
        Ok(self.state.clone())
    }

    /// 增量保存设置表（避免切换主题/置顶/折叠时整库重写全部待办与附件）
    fn persist_settings_only(&mut self) -> Result<AppStateData, String> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("开启设置事务失败: {}", e))?;
        save_settings_in_tx(&tx, &self.state.settings)?;
        tx.commit()
            .map_err(|e| format!("提交设置事务失败: {}", e))?;
        Ok(self.state.clone())
    }

    pub fn current_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    pub fn attachment_path(&self, kind: &str, file_name: &str) -> Result<PathBuf, String> {
        if file_name.contains('/') || file_name.contains('\\') || file_name.contains("..") {
            return Err("非法附件文件名".to_string());
        }
        let base = match kind {
            "image" => self.images_dir.clone(),
            "note-image" => self.note_images_dir(),
            _ => self.files_dir.clone(),
        };
        let p = base.join(file_name);
        if !p.exists() {
            return Err("附件文件不存在".to_string());
        }
        Ok(p)
    }

    pub fn get_storage_info(&self) -> StorageInfo {
        let def = default_data_dir();
        let db_size_bytes = fs::metadata(&self.db_file).map(|m| m.len()).unwrap_or(0);
        let in_notes: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM note_images WHERE deleted_at = ''", [], |row| row.get(0))
            .unwrap_or(0);
        let image_count = in_notes + self.state.items.iter().map(|i| i.images.len()).sum::<usize>();
        let file_count: usize = self.state.items.iter().map(|i| i.files.len()).sum();
        let total_events: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM item_events", [], |row| row.get(0))
            .unwrap_or(0);
        StorageInfo {
            db_dir: self.data_dir.display().to_string(),
            db_file: self.db_file.display().to_string(),
            default_dir: def.display().to_string(),
            is_default: paths_equal(&self.data_dir, &def),
            db_size_bytes,
            image_count,
            file_count,
            days_recorded: self.state.daily_logs.len(),
            total_events,
            platform: platform_label().to_string(),
        }
    }

    pub fn switch_data_dir(&mut self, raw_dir: &str) -> Result<SwitchDirResult, String> {
        let target_dir = if raw_dir.trim().is_empty() {
            default_data_dir()
        } else {
            expand_user_path(raw_dir)
        };

        let (target_images_dir, target_files_dir, target_drafts_dir) = ensure_subfolders(&target_dir)?;

        if paths_equal(&self.data_dir, &target_dir) {
            return Ok(SwitchDirResult {
                state: self.state.clone(),
                storage: self.get_storage_info(),
                mode: "unchanged".to_string(),
            });
        }

        let target_db_file = target_dir.join(DB_FILENAME);
        let target_existed = target_db_file.exists();
        let mut new_conn = open_and_init_db(&target_db_file)?;

        let (next_state, mode) = if target_existed && !db_is_empty(&new_conn)? {
            let loaded = load_state_from_db(&new_conn)?;
            (loaded, "loaded".to_string())
        } else {
            for item in &self.state.items {
                for img in &item.images {
                    let src = self.images_dir.join(&img.file_name);
                    let dst = target_images_dir.join(&img.file_name);
                    if src.exists() && !dst.exists() {
                        let _ = fs::copy(&src, &dst);
                    }
                }
                for f in &item.files {
                    let src = self.files_dir.join(&f.file_name);
                    let dst = target_files_dir.join(&f.file_name);
                    if src.exists() && !dst.exists() {
                        let _ = fs::copy(&src, &dst);
                    }
                }
            }
            let mut migrating = self.state.clone();
            save_state_to_db(&mut new_conn, &mut migrating)?;
            if let Ok(mut stmt) = self.conn.prepare(
                "SELECT item_id, event_type, event_date, event_at, payload FROM item_events ORDER BY id ASC",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                }) {
                    for r in rows.flatten() {
                        let _ = new_conn.execute(
                            "INSERT INTO item_events (item_id, event_type, event_date, event_at, payload) VALUES (?1, ?2, ?3, ?4, ?5)",
                            params![r.0, r.1, r.2, r.3, r.4],
                        );
                    }
                }
            }
            if let Ok(entries) = fs::read_dir(&self.drafts_dir) {
                for entry in entries.flatten() {
                    if let Some(name) = entry.file_name().to_str() {
                        let dst = target_drafts_dir.join(name);
                        if !dst.exists() {
                            let _ = fs::copy(entry.path(), dst);
                        }
                    }
                }
            }
            if let Ok(raw_draft) = self.conn.query_row(
                "SELECT value FROM settings WHERE key = 'quickDraftJson'",
                [],
                |row| row.get::<_, String>(0),
            ) {
                let _ = new_conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES ('quickDraftJson', ?1)",
                    params![raw_draft],
                );
            }
            if let Ok(mut stmt) = self.conn.prepare(
                "SELECT id, name, content, sort_order, created_at, updated_at, deleted_at FROM tag_notes",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i32>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                }) {
                    for r in rows.flatten() {
                        let _ = new_conn.execute(
                            "INSERT OR REPLACE INTO tag_notes (id, name, content, sort_order, created_at, updated_at, deleted_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                            params![r.0, r.1, r.2, r.3, r.4, r.5, r.6],
                        );
                    }
                }
            }
            self.copy_note_images(&new_conn, &target_dir)?;
            if let Ok(active_tag) = self.conn.query_row(
                "SELECT value FROM settings WHERE key = 'activeNoteTagId'",
                [],
                |row| row.get::<_, String>(0),
            ) {
                let _ = new_conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES ('activeNoteTagId', ?1)",
                    params![active_tag],
                );
            }
            (migrating, "migrated".to_string())
        };

        let def = default_data_dir();
        if paths_equal(&target_dir, &def) {
            write_bootstrap_dir(&self.bootstrap_file, None)?;
        } else {
            write_bootstrap_dir(&self.bootstrap_file, Some(&target_dir))?;
        }

        self.data_dir = target_dir;
        self.db_file = target_db_file;
        self.images_dir = target_images_dir;
        self.files_dir = target_files_dir;
        self.drafts_dir = target_drafts_dir;
        self.conn = new_conn;
        self.state = next_state;
        self.undo_stack.clear();

        Ok(SwitchDirResult {
            state: self.state.clone(),
            storage: self.get_storage_info(),
            mode,
        })
    }

    pub fn get_state(&mut self) -> AppStateData {
        if let Ok(logs) = sync_daily_logs(&self.conn, &self.state.items) {
            self.state.daily_logs = logs;
        }
        self.state.clone()
    }

    pub fn settings(&self) -> &AppSettings {
        &self.state.settings
    }

    /// 退回上一步。只退待办，设置留着现在的：撤一条待办，不该把后来点的置顶、改的窗口大小也撤掉
    pub fn undo(&mut self) -> Result<Option<UndoResult>, String> {
        if let Some(prev) = self.undo_stack.pop_back() {
            self.state = AppStateData {
                settings: std::mem::take(&mut self.state.settings),
                ..prev
            };
            let state = self.persist()?;
            Ok(Some(UndoResult {
                state,
                remaining: self.undo_stack.len(),
            }))
        } else {
            Ok(None)
        }
    }

    pub fn last_backup_dir(&self) -> Option<&PathBuf> {
        self.last_backup_dir.as_ref()
    }

    /// 一键备份当前数据目录（使用 SQLite VACUUM INTO 生成事务一致的完整库副本，并打包图片/文件/草稿附件）
    pub fn backup_data_dir(&mut self, dest_parent: &Path) -> Result<BackupResult, String> {
        fs::create_dir_all(dest_parent)
            .map_err(|e| format!("无法创建备份目标目录: {}", e))?;

        let ts_slug = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let mut folder_name = format!("TODOT_backup_{}", ts_slug);
        let mut backup_dir = dest_parent.join(&folder_name);
        let mut seq = 2u32;
        while backup_dir.exists() {
            folder_name = format!("TODOT_backup_{}_{}", ts_slug, seq);
            backup_dir = dest_parent.join(&folder_name);
            seq += 1;
        }

        let dst_images = backup_dir.join("images");
        let dst_files = backup_dir.join("files");
        let dst_drafts = backup_dir.join("drafts");
        let dst_note_images = note_images::dir_in(&backup_dir);
        fs::create_dir_all(&dst_images).map_err(|e| format!("创建备份目录失败: {}", e))?;
        fs::create_dir_all(&dst_files).map_err(|e| format!("创建备份目录失败: {}", e))?;
        fs::create_dir_all(&dst_drafts).map_err(|e| format!("创建备份目录失败: {}", e))?;
        fs::create_dir_all(&dst_note_images).map_err(|e| format!("创建备份目录失败: {}", e))?;

        // 先将 WAL 刷盘，优先使用 SQLite 原生 VACUUM INTO 导出干净一致的独立库文件
        self.checkpoint_and_flush();
        let dst_db = backup_dir.join(DB_FILENAME);
        let dst_db_str = dst_db.to_string_lossy().to_string();
        if self.conn.execute("VACUUM INTO ?1", params![dst_db_str]).is_err() {
            if dst_db.exists() {
                let _ = fs::remove_file(&dst_db);
            }
            fs::copy(&self.db_file, &dst_db)
                .map_err(|e| format!("复制数据库文件失败: {}", e))?;
        }
        let db_size_bytes = fs::metadata(&dst_db).map(|m| m.len()).unwrap_or(0);

        let copy_flat_dir = |src_dir: &Path, dst_dir: &Path| -> Result<(usize, u64), String> {
            let mut count = 0usize;
            let mut bytes = 0u64;
            if let Ok(entries) = fs::read_dir(src_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(name) = path.file_name() {
                            let target = dst_dir.join(name);
                            let copied = fs::copy(&path, &target)
                                .map_err(|e| format!("备份附件 {:?} 失败: {}", name, e))?;
                            count += 1;
                            bytes += copied;
                        }
                    }
                }
            }
            Ok((count, bytes))
        };

        let (item_images, item_image_bytes) = copy_flat_dir(&self.images_dir, &dst_images)?;
        let (note_images, note_image_bytes) = copy_flat_dir(&self.note_images_dir(), &dst_note_images)?;
        let (image_count, image_bytes) = (item_images + note_images, item_image_bytes + note_image_bytes);
        let (file_count, file_bytes) = copy_flat_dir(&self.files_dir, &dst_files)?;
        let (draft_count, draft_bytes) = copy_flat_dir(&self.drafts_dir, &dst_drafts)?;
        let created_at = now_local_str();

        let manifest = serde_json::json!({
            "app": "TODOT",
            "createdAt": created_at,
            "sourceDir": self.data_dir.display().to_string(),
            "dbFile": DB_FILENAME,
            "dbSizeBytes": db_size_bytes,
            "imageCount": image_count,
            "fileCount": file_count,
            "draftCount": draft_count,
        });
        let manifest_path = backup_dir.join("backup_manifest.json");
        let manifest_bytes = serde_json::to_string_pretty(&manifest)
            .map(|s| {
                let _ = fs::write(&manifest_path, &s);
                s.len() as u64
            })
            .unwrap_or(0);

        let total_bytes = db_size_bytes + image_bytes + file_bytes + draft_bytes + manifest_bytes;
        self.last_backup_dir = Some(backup_dir.clone());

        Ok(BackupResult {
            backup_dir: backup_dir.display().to_string(),
            folder_name,
            db_size_bytes,
            image_count,
            file_count,
            draft_count,
            total_bytes,
            created_at,
        })
    }

    /// 通用附件落盘辅助函数（支持零拷贝 sourcePath 或 base64 dataUrl，自动区分图片与普通文件）
    fn materialize_attachment(
        &self,
        input: &PendingAttachmentInput,
    ) -> Result<(Option<ImageAttachment>, Option<FileAttachment>), String> {
        let now_str = now_local_str();
        let mut mime = input.mime.trim().to_string();
        let name = if input.name.trim().is_empty() {
            "attachment".to_string()
        } else {
            input.name.trim().to_string()
        };

        if mime.is_empty() {
            let ext = Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            mime = guess_mime_from_ext(ext).to_string();
        }

        let is_img = input.kind == "image" || is_image_mime_or_ext(&mime, &name);
        let ext = ext_from_name_or_mime(&name, &mime);
        let att_id = new_id(if is_img { "img" } else { "fil" });
        let file_name = format!("{}.{}", att_id, ext);
        let dst_path = if is_img {
            self.images_dir.join(&file_name)
        } else {
            self.files_dir.join(&file_name)
        };

        let (written_mime, size_bytes) = write_attachment(input, &dst_path)?;
        if !written_mime.is_empty() {
            mime = written_mime;
        }

        if is_img {
            Ok((
                Some(ImageAttachment {
                    id: att_id,
                    name,
                    file_name,
                    mime,
                    added_at: now_str,
                }),
                None,
            ))
        } else {
            Ok((
                None,
                Some(FileAttachment {
                    id: att_id,
                    name,
                    file_name,
                    mime,
                    size_bytes,
                    added_at: now_str,
                }),
            ))
        }
    }

    pub fn add_item_with_attachments(
        &mut self,
        text: String,
        notes: String,
        due_at: String,
        attachments: Vec<PendingAttachmentInput>,
        important: bool,
        recurrence: &str,
    ) -> Result<AppStateData, String> {
        let mut clean = text.trim().to_string();
        let clean_notes = notes.trim().to_string();
        if clean.is_empty() {
            if let Some(first) = attachments.first() {
                clean = first.name.clone();
            } else {
                return Ok(self.state.clone());
            }
        }

        let mut images = Vec::new();
        let mut files = Vec::new();
        for att in &attachments {
            let (img_opt, file_opt) = self.materialize_attachment(att)?;
            if let Some(img) = img_opt {
                images.push(img);
            }
            if let Some(f) = file_opt {
                files.push(f);
            }
        }

        self.remember_undo();
        let min_order = self.state.items.iter().map(|i| i.order).min().unwrap_or(0);
        let final_due = {
            let trimmed = due_at.trim();
            if trimmed.is_empty() {
                default_due_str()
            } else {
                trimmed.to_string()
            }
        };
        let now_str = now_local_str();
        let id = new_id("t");
        let item = TodoItem {
            id: id.clone(),
            text: clean,
            notes: clean_notes,
            verify_note: String::new(),
            created_date: date_part(&now_str),
            started_at: now_str.clone(),
            created_at: now_str,
            initial_due_at: final_due.clone(),
            due_at: final_due.clone(),
            completed_at: String::new(),
            completed_date: String::new(),
            deleted_at: String::new(),
            images,
            files,
            done: false,
            important,
            order: min_order - 1,
            recurrence: normalize_recurrence(recurrence).to_string(),
            recurrence_spawned_id: String::new(),
        };
        self.state.items.insert(0, item);
        let res = self.persist()?;
        append_event(&self.conn, &id, "created", &final_due);
        Ok(res)
    }

    pub fn add_attachments_to_item(
        &mut self,
        item_id: &str,
        attachments: Vec<PendingAttachmentInput>,
    ) -> Result<AppStateData, String> {
        if attachments.is_empty() {
            return Ok(self.state.clone());
        }
        let mut new_imgs = Vec::new();
        let mut new_files = Vec::new();
        for att in &attachments {
            let (img_opt, file_opt) = self.materialize_attachment(att)?;
            if let Some(img) = img_opt {
                new_imgs.push(img);
            }
            if let Some(f) = file_opt {
                new_files.push(f);
            }
        }

        self.remember_undo();
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == item_id) {
            let tx = self
                .conn
                .transaction()
                .map_err(|e| format!("开启附件事务失败: {}", e))?;
            {
                let mut img_stmt = tx
                    .prepare(
                        "INSERT INTO item_images (id, item_id, name, file_name, mime, added_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| e.to_string())?;
                for img in &new_imgs {
                    img_stmt
                        .execute(params![
                            img.id,
                            item.id,
                            img.name,
                            img.file_name,
                            img.mime,
                            img.added_at,
                        ])
                        .map_err(|e| e.to_string())?;
                }
                let mut file_stmt = tx
                    .prepare(
                        "INSERT INTO item_files (id, item_id, name, file_name, mime, size_bytes, added_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    )
                    .map_err(|e| e.to_string())?;
                for f in &new_files {
                    file_stmt
                        .execute(params![
                            f.id,
                            item.id,
                            f.name,
                            f.file_name,
                            f.mime,
                            f.size_bytes as i64,
                            f.added_at,
                        ])
                        .map_err(|e| e.to_string())?;
                }
            }
            tx.commit()
                .map_err(|e| format!("提交附件事务失败: {}", e))?;
            item.images.extend(new_imgs);
            item.files.extend(new_files);
        }
        Ok(self.state.clone())
    }

    pub fn update_item(
        &mut self,
        id: &str,
        patch: UpdateItemPatch,
        record_undo: bool,
    ) -> Result<AppStateData, String> {
        if record_undo {
            self.remember_undo();
        }
        let mut started_changed_to: Option<String> = None;
        let mut initial_due_changed_to: Option<String> = None;
        let mut due_changed_to: Option<String> = None;
        let mut done_event: Option<&'static str> = None;
        let mut mutated = false;
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == id) {
            if let Some(text) = patch.text {
                let clean = text.trim().to_string();
                if !clean.is_empty() && item.text != clean {
                    item.text = clean;
                    mutated = true;
                }
            }
            if let Some(notes) = patch.notes {
                if item.notes != notes {
                    item.notes = notes;
                    mutated = true;
                }
            }
            if let Some(verify_note) = patch.verify_note {
                if item.verify_note != verify_note {
                    item.verify_note = verify_note;
                    mutated = true;
                }
            }
            if let Some(started_at) = patch.started_at {
                let clean = started_at.trim().to_string();
                let next = if clean.is_empty() {
                    item.created_at.clone()
                } else {
                    clean
                };
                if item.started_at != next {
                    started_changed_to = Some(next.clone());
                    item.started_at = next;
                    mutated = true;
                }
            }
            if let Some(initial_due_at) = patch.initial_due_at {
                let clean = initial_due_at.trim().to_string();
                if !clean.is_empty() && item.initial_due_at != clean {
                    initial_due_changed_to = Some(clean.clone());
                    item.initial_due_at = clean;
                    mutated = true;
                }
            }
            if let Some(due_at) = patch.due_at {
                let clean = due_at.trim().to_string();
                if item.due_at != clean {
                    if item.initial_due_at.is_empty() && !clean.is_empty() {
                        item.initial_due_at = clean.clone();
                    }
                    due_changed_to = Some(clean.clone());
                    item.due_at = clean;
                    mutated = true;
                }
            }
            if let Some(done) = patch.done {
                if item.done != done {
                    item.done = done;
                    if done {
                        let now_str = now_local_str();
                        item.completed_date = date_part(&now_str);
                        item.completed_at = now_str;
                        done_event = Some("completed");
                    } else {
                        item.completed_at.clear();
                        item.completed_date.clear();
                        done_event = Some("reopened");
                    }
                    mutated = true;
                }
            }
            if let Some(important) = patch.important {
                if item.important != important {
                    item.important = important;
                    mutated = true;
                }
            }
            if let Some(recurrence) = patch.recurrence {
                let norm = normalize_recurrence(&recurrence).to_string();
                if item.recurrence != norm {
                    item.recurrence = norm;
                    mutated = true;
                }
            }
        }
        if !mutated {
            return Ok(self.state.clone());
        }
        let need_daily_refresh = due_changed_to.is_some() || done_event.is_some();
        let mut res = self.persist_single_item_by_id(id, need_daily_refresh)?;
        if let Some(new_start) = started_changed_to {
            append_event(&self.conn, id, "started_changed", &new_start);
        }
        if let Some(new_init_due) = initial_due_changed_to {
            append_event(&self.conn, id, "initial_due_changed", &new_init_due);
        }
        if let Some(new_due) = due_changed_to {
            append_event(&self.conn, id, "due_changed", &new_due);
        }
        if let Some(ev) = done_event {
            append_event(&self.conn, id, ev, "");
            if ev == "completed" && self.spawn_next_recurrence_if_needed(id)?.is_some() {
                res = self.state.clone();
            }
        }
        Ok(res)
    }

    /// 勾选完成周期任务时增量生成下一期任务（含防重检查：反复勾选/取消不会无限复制）
    fn spawn_next_recurrence_if_needed(&mut self, source_id: &str) -> Result<Option<String>, String> {
        let Some(src) = self.state.items.iter().find(|x| x.id == source_id).cloned() else {
            return Ok(None);
        };
        if !src.done {
            return Ok(None);
        }
        let rec = normalize_recurrence(&src.recurrence);
        if rec.is_empty() {
            return Ok(None);
        }
        if !src.recurrence_spawned_id.is_empty()
            && self
                .state
                .items
                .iter()
                .any(|x| x.id == src.recurrence_spawned_id)
        {
            return Ok(None);
        }
        let Some(next_due) =
            compute_next_recurrence_due(&src.due_at, rec, Local::now().naive_local())
        else {
            return Ok(None);
        };

        let now_str = now_local_str();
        let next_id = new_id("t");
        let min_order = self.state.items.iter().map(|i| i.order).min().unwrap_or(0);
        let next_item = TodoItem {
            id: next_id.clone(),
            text: src.text,
            notes: src.notes,
            verify_note: String::new(),
            created_date: date_part(&now_str),
            started_at: now_str.clone(),
            created_at: now_str,
            initial_due_at: next_due.clone(),
            due_at: next_due.clone(),
            completed_at: String::new(),
            completed_date: String::new(),
            deleted_at: String::new(),
            images: Vec::new(),
            files: Vec::new(),
            done: false,
            important: src.important,
            order: min_order - 1,
            recurrence: rec.to_string(),
            recurrence_spawned_id: String::new(),
        };

        self.conn
            .execute(
                "INSERT INTO items (id, text, notes, verify_note, started_at, initial_due_at, due_at, created_at, created_date, completed_at, completed_date, deleted_at, done, important, sort_order, recurrence, recurrence_spawned_id)
                 VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7, ?8, '', '', '', 0, ?9, ?10, ?11, '')",
                params![
                    next_item.id,
                    next_item.text,
                    next_item.notes,
                    next_item.started_at,
                    next_item.initial_due_at,
                    next_item.due_at,
                    next_item.created_at,
                    next_item.created_date,
                    if next_item.important { 1 } else { 0 },
                    next_item.order,
                    next_item.recurrence,
                ],
            )
            .map_err(|e| format!("生成下一期周期任务失败: {}", e))?;

        self.conn
            .execute(
                "UPDATE items SET recurrence_spawned_id = ?1 WHERE id = ?2",
                params![next_id, source_id],
            )
            .map_err(|e| format!("关联周期任务记录失败: {}", e))?;

        if let Some(orig) = self.state.items.iter_mut().find(|x| x.id == source_id) {
            orig.recurrence_spawned_id = next_id.clone();
        }
        self.state.items.insert(0, next_item);
        self.state.daily_logs = sync_daily_logs(&self.conn, &self.state.items)?;
        append_event(&self.conn, &next_id, "recurrence_spawned", &next_due);
        Ok(Some(next_id))
    }

    pub fn toggle_done(&mut self, id: &str) -> Result<AppStateData, String> {
        self.remember_undo();
        let mut ev: Option<&'static str> = None;
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == id) {
            item.done = !item.done;
            if item.done {
                let now_str = now_local_str();
                item.completed_date = date_part(&now_str);
                item.completed_at = now_str;
                ev = Some("completed");
            } else {
                item.completed_at.clear();
                item.completed_date.clear();
                ev = Some("reopened");
            }
        }
        let mut res = self.persist_single_item_by_id(id, true)?;
        if let Some(event_type) = ev {
            append_event(&self.conn, id, event_type, "");
            if event_type == "completed" && self.spawn_next_recurrence_if_needed(id)?.is_some() {
                res = self.state.clone();
            }
        }
        Ok(res)
    }

    /// 带着验证结果与可选凭证附件原子完成一条待办（单步记入撤销栈，撤销时同时回滚完成状态、验证结论与凭证附件）
    pub fn complete_item_with_verify(
        &mut self,
        id: &str,
        verify_note: String,
        attachments: Vec<PendingAttachmentInput>,
    ) -> Result<AppStateData, String> {
        let clean_note = verify_note.trim().to_string();
        if self.state.settings.verify_required && clean_note.is_empty() && attachments.is_empty() {
            return Err("请填写验证结果或添加凭证附件后再确认完成".to_string());
        }
        if !self.state.items.iter().any(|x| x.id == id) {
            return Err("未找到对应的待办条目".to_string());
        }

        let mut new_imgs = Vec::new();
        let mut new_files = Vec::new();
        for att in &attachments {
            let (img_opt, file_opt) = self.materialize_attachment(att)?;
            if let Some(img) = img_opt {
                new_imgs.push(img);
            }
            if let Some(f) = file_opt {
                new_files.push(f);
            }
        }

        self.remember_undo();
        if !new_imgs.is_empty() || !new_files.is_empty() {
            let tx = self
                .conn
                .transaction()
                .map_err(|e| format!("开启验证附件事务失败: {}", e))?;
            {
                let mut img_stmt = tx
                    .prepare(
                        "INSERT INTO item_images (id, item_id, name, file_name, mime, added_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    )
                    .map_err(|e| e.to_string())?;
                for img in &new_imgs {
                    img_stmt
                        .execute(params![
                            img.id,
                            id,
                            img.name,
                            img.file_name,
                            img.mime,
                            img.added_at,
                        ])
                        .map_err(|e| e.to_string())?;
                }
                let mut file_stmt = tx
                    .prepare(
                        "INSERT INTO item_files (id, item_id, name, file_name, mime, size_bytes, added_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    )
                    .map_err(|e| e.to_string())?;
                for f in &new_files {
                    file_stmt
                        .execute(params![
                            f.id,
                            id,
                            f.name,
                            f.file_name,
                            f.mime,
                            f.size_bytes as i64,
                            f.added_at,
                        ])
                        .map_err(|e| e.to_string())?;
                }
            }
            tx.commit()
                .map_err(|e| format!("提交验证附件事务失败: {}", e))?;
        }

        let mut became_done = false;
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == id) {
            item.verify_note = clean_note.clone();
            item.images.extend(new_imgs);
            item.files.extend(new_files);
            if !item.done {
                item.done = true;
                let now_str = now_local_str();
                item.completed_date = date_part(&now_str);
                item.completed_at = now_str;
                became_done = true;
            }
        }
        let mut res = self.persist_single_item_by_id(id, true)?;
        if became_done {
            append_event(&self.conn, id, "completed", &clean_note);
            if self.spawn_next_recurrence_if_needed(id)?.is_some() {
                res = self.state.clone();
            }
        }
        Ok(res)
    }

    pub fn toggle_important(&mut self, id: &str) -> Result<AppStateData, String> {
        self.remember_undo();
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == id) {
            item.important = !item.important;
        }
        self.persist_single_item_by_id(id, false)
    }

    pub fn remove_item(&mut self, id: &str) -> Result<AppStateData, String> {
        if let Some(idx) = self.state.items.iter().position(|x| x.id == id) {
            self.remember_undo();
            self.state.items.remove(idx);
            let now_str = now_local_str();
            self.conn
                .execute(
                    "UPDATE items SET deleted_at = ?1 WHERE id = ?2",
                    params![now_str, id],
                )
                .map_err(|e| format!("软删除待办失败: {}", e))?;
            self.state.daily_logs = sync_daily_logs(&self.conn, &self.state.items)?;
            append_event(&self.conn, id, "deleted", "");
            return Ok(self.state.clone());
        }
        Ok(self.state.clone())
    }

    pub fn reorder(&mut self, dragged_id: &str, target_id: &str) -> Result<AppStateData, String> {
        if dragged_id == target_id {
            return Ok(self.state.clone());
        }
        let mut sorted = self.state.items.clone();
        sorted.sort_by_key(|x| x.order);
        let from = sorted.iter().position(|x| x.id == dragged_id);
        let to = sorted.iter().position(|x| x.id == target_id);
        if let (Some(f), Some(t)) = (from, to) {
            self.remember_undo();
            let moved = sorted.remove(f);
            sorted.insert(t, moved);
            let tx = self
                .conn
                .transaction()
                .map_err(|e| format!("开启排序事务失败: {}", e))?;
            {
                let mut stmt = tx
                    .prepare("UPDATE items SET sort_order = ?1 WHERE id = ?2")
                    .map_err(|e| e.to_string())?;
                for (idx, item) in sorted.iter_mut().enumerate() {
                    item.order = idx as i32;
                    stmt.execute(params![item.order, item.id])
                        .map_err(|e| e.to_string())?;
                }
            }
            tx.commit()
                .map_err(|e| format!("提交排序事务失败: {}", e))?;
            self.state.items = sorted;
            return Ok(self.state.clone());
        }
        Ok(self.state.clone())
    }

    pub fn remove_image(&mut self, item_id: &str, image_id: &str) -> Result<AppStateData, String> {
        self.remember_undo();
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == item_id) {
            item.images.retain(|img| img.id != image_id);
        }
        self.conn
            .execute(
                "DELETE FROM item_images WHERE id = ?1 AND item_id = ?2",
                params![image_id, item_id],
            )
            .map_err(|e| format!("移除图片记录失败: {}", e))?;
        Ok(self.state.clone())
    }

    pub fn remove_file(&mut self, item_id: &str, file_id: &str) -> Result<AppStateData, String> {
        self.remember_undo();
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == item_id) {
            item.files.retain(|f| f.id != file_id);
        }
        self.conn
            .execute(
                "DELETE FROM item_files WHERE id = ?1 AND item_id = ?2",
                params![file_id, item_id],
            )
            .map_err(|e| format!("移除文件记录失败: {}", e))?;
        Ok(self.state.clone())
    }

    pub fn read_image_data_url(&self, kind: &str, file_name: &str, mime: &str) -> Result<String, String> {
        let path = self.attachment_path(kind, file_name)?;
        let bytes = fs::read(&path).map_err(|e| format!("读取图片失败: {}", e))?;
        let encoded = BASE64.encode(bytes);
        Ok(format!("data:{};base64,{}", mime, encoded))
    }

    pub fn update_settings(&mut self, patch: UpdateSettingsPatch) -> Result<AppStateData, String> {
        if let Some(theme) = patch.theme {
            if theme == "graphite" || theme == "ceramic" {
                self.state.settings.theme = theme;
            }
        }
        if let Some(v) = patch.always_on_top {
            self.state.settings.always_on_top = v;
        }
        if let Some(v) = patch.translucent {
            self.state.settings.translucent = v;
        }
        if let Some(v) = patch.shaded {
            self.state.settings.shaded = v;
        }
        if let Some(v) = patch.done_collapsed {
            self.state.settings.done_collapsed = v;
        }
        if let Some(v) = patch.hotkey_enabled {
            self.state.settings.hotkey_enabled = v;
        }
        if let Some(v) = patch.quick_add_hotkey {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                self.state.settings.quick_add_hotkey = trimmed.to_string();
            }
        }
        if let Some(v) = patch.summon_enabled {
            self.state.settings.summon_enabled = v;
        }
        if let Some(v) = patch.summon_hotkey {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                self.state.settings.summon_hotkey = trimmed.to_string();
            }
        }
        if let Some(v) = patch.window_keys {
            self.state.settings.window_keys = v;
        }
        if let Some(v) = patch.overdue_alert_enabled {
            self.state.settings.overdue_alert_enabled = v;
        }
        if let Some(v) = patch.overdue_alert_sound {
            self.state.settings.overdue_alert_sound = v;
        }
        if let Some(mode) = patch.verify_on_complete {
            if matches!(mode.as_str(), "all" | "important" | "off") {
                self.state.settings.verify_on_complete = mode;
            }
        }
        if let Some(v) = patch.verify_required {
            self.state.settings.verify_required = v;
        }
        if let Some(v) = patch.update_check_enabled {
            self.state.settings.update_check_enabled = v;
        }
        if let Some(v) = patch.skipped_update {
            self.state.settings.skipped_update = v;
        }
        if let Some(v) = patch.edge_dock_enabled {
            self.state.settings.edge_dock_enabled = v;
            if !v {
                self.state.settings.dock_edge = "none".to_string();
            }
        }
        if let Some(edge) = patch.dock_edge {
            if matches!(edge.as_str(), "none" | "left" | "right" | "top") {
                self.state.settings.dock_edge = edge;
            }
        }
        if let Some(w) = patch.window_width {
            self.state.settings.window_width = w.clamp(300.0, 960.0);
        }
        if let Some(h) = patch.window_height {
            self.state.settings.window_height = h.clamp(320.0, 1200.0);
        }
        if let Some(draft) = patch.main_draft_text {
            self.state.settings.main_draft_text = draft;
        }
        self.persist_settings_only()
    }

    /// 延后某条待办的截止时间（以当前时间与原截止时间中较晚者为基准向后推迟 minutes 分钟）
    pub fn snooze_item(&mut self, id: &str, minutes: i64) -> Result<AppStateData, String> {
        let now = Local::now().naive_local();
        let mut new_due_for_event: Option<String> = None;

        self.remember_undo();
        if let Some(item) = self.state.items.iter_mut().find(|x| x.id == id) {
            if item.initial_due_at.is_empty() && !item.due_at.is_empty() {
                item.initial_due_at = item.due_at.clone();
            }
            let parsed_due = chrono::NaiveDateTime::parse_from_str(&item.due_at, "%Y-%m-%dT%H:%M").ok();
            let base = match parsed_due {
                Some(dt) if dt > now => dt,
                _ => now,
            };
            let next_dt = base + chrono::Duration::minutes(minutes);
            let next_str = next_dt.format("%Y-%m-%dT%H:%M").to_string();
            item.due_at = next_str.clone();
            new_due_for_event = Some(next_str);
        }
        let res = self.persist_single_item_by_id(id, true)?;
        if let Some(d) = new_due_for_event {
            append_event(&self.conn, id, "snoozed", &d);
        }
        Ok(res)
    }

    /// macOS 上传进来的是系统的点，别处是物理像素
    pub fn save_window_pos(&mut self, x: i32, y: i32) {
        let points = cfg!(target_os = "macos");
        let s = &self.state.settings;
        if (s.window_x, s.window_y, s.window_points) == (Some(x), Some(y), points) {
            return;
        }
        self.state.settings.window_points = points;
        self.state.settings.window_x = Some(x);
        self.state.settings.window_y = Some(y);
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('windowX', ?1)",
            params![x.to_string()],
        );
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('windowY', ?1)",
            params![y.to_string()],
        );
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('windowPoints', ?1)",
            params![points.to_string()],
        );
    }

    pub fn save_window_size(&mut self, w: f64, h: f64) {
        let cw = w.round().clamp(300.0, 960.0);
        let ch = h.round().clamp(320.0, 1200.0);
        if (self.state.settings.window_width - cw).abs() < 1.0
            && (self.state.settings.window_height - ch).abs() < 1.0
        {
            return;
        }
        self.state.settings.window_width = cw;
        self.state.settings.window_height = ch;
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('windowWidth', ?1)",
            params![format!("{:.0}", cw)],
        );
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('windowHeight', ?1)",
            params![format!("{:.0}", ch)],
        );
    }

    pub fn save_dock_edge(&mut self, edge: &str) {
        if !matches!(edge, "none" | "left" | "right" | "top") {
            return;
        }
        if self.state.settings.dock_edge == edge {
            return;
        }
        self.state.settings.dock_edge = edge.to_string();
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('dockEdge', ?1)",
            params![edge],
        );
    }

    pub fn save_dock_along(&mut self, along: f64) {
        self.state.settings.dock_along = Some(along);
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('dockAlong', ?1)",
            params![along.to_string()],
        );
    }

    pub fn save_main_draft(&mut self, text: &str) {
        if self.state.settings.main_draft_text == text {
            return;
        }
        self.state.settings.main_draft_text = text.to_string();
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('mainDraftText', ?1)",
            params![text],
        );
    }

    fn load_raw_quick_draft(&self) -> QuickDraft {
        let mut draft = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'quickDraftJson'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|s| serde_json::from_str::<QuickDraft>(&s).ok())
            .unwrap_or_default();
        // 过滤掉已不存在于磁盘的草稿附件
        draft
            .attachments
            .retain(|a| self.drafts_dir.join(&a.staged_file).is_file());
        draft
    }

    fn write_raw_quick_draft(&self, draft: &QuickDraft) -> Result<(), String> {
        let mut clean = draft.clone();
        for att in &mut clean.attachments {
            att.preview_data_url = None;
        }
        let json = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('quickDraftJson', ?1)",
                params![json],
            )
            .map_err(|e| format!("保存快速输入草稿失败: {}", e))?;
        Ok(())
    }

    fn hydrate_quick_draft_previews(&self, mut draft: QuickDraft) -> QuickDraft {
        for att in &mut draft.attachments {
            if att.kind == "image" && att.size_bytes <= 4 * 1024 * 1024 {
                let p = self.drafts_dir.join(&att.staged_file);
                if let Ok(bytes) = fs::read(&p) {
                    att.preview_data_url =
                        Some(format!("data:{};base64,{}", att.mime, BASE64.encode(bytes)));
                }
            }
        }
        draft
    }

    pub fn get_quick_draft(&self) -> QuickDraft {
        let raw = self.load_raw_quick_draft();
        self.hydrate_quick_draft_previews(raw)
    }

    pub fn save_quick_draft_fields(
        &self,
        text: String,
        due_at: String,
        important: bool,
        ignored: Vec<String>,
    ) -> Result<QuickDraft, String> {
        let mut draft = self.load_raw_quick_draft();
        draft.text = text;
        draft.due_at = due_at;
        draft.important = important;
        draft.ignored = ignored;
        draft.updated_at = now_local_str();
        self.write_raw_quick_draft(&draft)?;
        Ok(self.hydrate_quick_draft_previews(draft))
    }

    pub fn add_quick_draft_attachments(
        &self,
        inputs: Vec<PendingAttachmentInput>,
    ) -> Result<QuickDraft, String> {
        let mut draft = self.load_raw_quick_draft();
        for input in &inputs {
            let mut mime = input.mime.trim().to_string();
            let name = if input.name.trim().is_empty() {
                "attachment".to_string()
            } else {
                input.name.trim().to_string()
            };
            if mime.is_empty() {
                let ext = Path::new(&name)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("");
                mime = guess_mime_from_ext(ext).to_string();
            }
            let is_img = input.kind == "image" || is_image_mime_or_ext(&mime, &name);
            let ext = ext_from_name_or_mime(&name, &mime);
            let att_id = new_id("drf");
            let staged_file = format!("{}.{}", att_id, ext);
            let dst = self.drafts_dir.join(&staged_file);

            let size_bytes: u64 = if let Some(ref src_str) = input.source_path {
                let src = Path::new(src_str);
                if !src.is_file() {
                    return Err(format!("源文件不存在: {}", src_str));
                }
                fs::copy(src, &dst).map_err(|e| format!("暂存草稿附件失败: {}", e))?
            } else if let Some(ref data_url) = input.data_url {
                let (header, b64) = data_url
                    .split_once(',')
                    .ok_or_else(|| "无效的附件数据格式".to_string())?;
                if let Some(m) = header
                    .strip_prefix("data:")
                    .and_then(|s| s.split(';').next())
                {
                    if !m.is_empty() {
                        mime = m.to_string();
                    }
                }
                let bytes = BASE64
                    .decode(b64.trim())
                    .map_err(|e| format!("草稿附件解码失败: {}", e))?;
                fs::write(&dst, &bytes).map_err(|e| format!("写入草稿附件失败: {}", e))?;
                bytes.len() as u64
            } else {
                continue;
            };

            draft.attachments.push(DraftAttachment {
                id: att_id,
                kind: if is_img { "image" } else { "file" }.to_string(),
                name,
                mime,
                size_bytes,
                staged_file,
                preview_data_url: None,
            });
        }
        draft.updated_at = now_local_str();
        self.write_raw_quick_draft(&draft)?;
        Ok(self.hydrate_quick_draft_previews(draft))
    }

    pub fn remove_quick_draft_attachment(&self, att_id: &str) -> Result<QuickDraft, String> {
        let mut draft = self.load_raw_quick_draft();
        let mut removed_files = Vec::new();
        draft.attachments.retain(|a| {
            if a.id == att_id {
                removed_files.push(a.staged_file.clone());
                false
            } else {
                true
            }
        });
        for f in removed_files {
            let _ = fs::remove_file(self.drafts_dir.join(f));
        }
        draft.updated_at = now_local_str();
        self.write_raw_quick_draft(&draft)?;
        Ok(self.hydrate_quick_draft_previews(draft))
    }

    pub fn clear_quick_draft(&self) -> Result<QuickDraft, String> {
        let draft = self.load_raw_quick_draft();
        for a in &draft.attachments {
            let _ = fs::remove_file(self.drafts_dir.join(&a.staged_file));
        }
        let empty = QuickDraft::default();
        self.write_raw_quick_draft(&empty)?;
        Ok(empty)
    }

    pub fn commit_quick_draft(
        &mut self,
        text: String,
        notes: String,
        due_at: String,
        important: bool,
        recurrence: &str,
    ) -> Result<AppStateData, String> {
        let draft = self.load_raw_quick_draft();
        let pending: Vec<PendingAttachmentInput> = draft
            .attachments
            .iter()
            .filter_map(|a| {
                let p = self.drafts_dir.join(&a.staged_file);
                if p.is_file() {
                    Some(PendingAttachmentInput {
                        kind: a.kind.clone(),
                        name: a.name.clone(),
                        mime: a.mime.clone(),
                        source_path: Some(p.display().to_string()),
                        data_url: None,
                    })
                } else {
                    None
                }
            })
            .collect();

        let next =
            self.add_item_with_attachments(text, notes, due_at, pending, important, recurrence)?;
        let _ = self.clear_quick_draft();
        Ok(next)
    }

    pub fn checkpoint_and_flush(&self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    /// 按指定日期（YYYY-MM-DD，为空则默认今日）生成结构化纯文本清单
    pub fn format_daily_export_text(&mut self, raw_date: &str) -> String {
        let target_date = if raw_date.trim().len() >= 10 {
            raw_date.trim()[..10].to_string()
        } else {
            today_date_str()
        };
        let state = self.get_state();
        format_daily_text_from_items(&state.items, &target_date, &now_local_str())
    }

    /// 聚合近 N 天（默认 7 / 30 天）的 daily_logs 与 item_events，驱动历史页轻量复盘趋势图
    pub fn get_review_analytics(&mut self, days: u32) -> Result<ReviewAnalytics, String> {
        let span = days.clamp(1, 90);
        if let Ok(logs) = sync_daily_logs(&self.conn, &self.state.items) {
            self.state.daily_logs = logs;
        }

        let today_naive = Local::now().date_naive();
        let start_naive = today_naive - Duration::days((span as i64) - 1);
        let start_str = start_naive.format("%Y-%m-%d").to_string();
        let today_str = today_naive.format("%Y-%m-%d").to_string();

        let mut snoozed_map: HashMap<String, usize> = HashMap::new();
        let mut shifted_map: HashMap<String, usize> = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT event_date, event_type, COUNT(*)
             FROM item_events
             WHERE event_date >= ?1 AND event_type IN ('snoozed', 'due_changed')
             GROUP BY event_date, event_type",
        ) {
            if let Ok(rows) = stmt.query_map(params![start_str], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?.max(0) as usize,
                ))
            }) {
                for (ev_date, ev_type, cnt) in rows.flatten() {
                    if ev_type == "snoozed" {
                        snoozed_map.insert(ev_date, cnt);
                    } else if ev_type == "due_changed" {
                        shifted_map.insert(ev_date, cnt);
                    }
                }
            }
        }

        let log_by_date: HashMap<&str, &DailySummary> = self
            .state
            .daily_logs
            .iter()
            .map(|l| (l.date.as_str(), l))
            .collect();

        let mut points = Vec::with_capacity(span as usize);
        let mut total_created = 0usize;
        let mut total_completed = 0usize;
        let mut total_snoozed = 0usize;
        let mut total_due_shifted = 0usize;
        let mut overdue_days = 0usize;

        for offset in 0..(span as i64) {
            let d = start_naive + Duration::days(offset);
            let ds = d.format("%Y-%m-%d").to_string();
            let log = log_by_date.get(ds.as_str()).copied();
            let created_count = log.map(|l| l.created_count).unwrap_or(0);
            let completed_count = log.map(|l| l.completed_count).unwrap_or(0);
            let carryover_count = log.map(|l| l.carryover_count).unwrap_or(0);
            let overdue_count = log.map(|l| l.overdue_count).unwrap_or(0);
            let pending_count = log.map(|l| l.pending_count).unwrap_or(0);
            let snoozed_count = snoozed_map.get(&ds).copied().unwrap_or(0);
            let due_shifted_count = shifted_map.get(&ds).copied().unwrap_or(0);

            total_created += created_count;
            total_completed += completed_count;
            total_snoozed += snoozed_count;
            total_due_shifted += due_shifted_count;
            if overdue_count > 0 {
                overdue_days += 1;
            }

            points.push(ReviewDayPoint {
                date: ds,
                created_count,
                completed_count,
                carryover_count,
                overdue_count,
                pending_count,
                snoozed_count,
                due_shifted_count,
            });
        }

        let mut on_time_completed = 0usize;
        let mut late_completed = 0usize;
        let mut postponed_completed = 0usize;
        let mut postponed_items = 0usize;
        let mut postponed_base = 0usize;
        for it in &self.state.items {
            if !it.deleted_at.is_empty() {
                continue;
            }
            let created_d = if it.created_date.is_empty() {
                date_part(&it.created_at)
            } else {
                it.created_date.clone()
            };
            let comp_d = if it.completed_date.is_empty() {
                date_part(&it.completed_at)
            } else {
                it.completed_date.clone()
            };
            let due_d = date_part(&it.due_at);
            let baseline_due = if it.initial_due_at.is_empty() {
                it.due_at.as_str()
            } else {
                it.initial_due_at.as_str()
            };
            let is_postponed =
                !baseline_due.is_empty() && !it.due_at.is_empty() && it.due_at.as_str() > baseline_due;

            let in_window_created = !created_d.is_empty() && created_d >= start_str && created_d <= today_str;
            let in_window_done = it.done && !comp_d.is_empty() && comp_d >= start_str && comp_d <= today_str;
            let in_window_active_due =
                !it.done && !due_d.is_empty() && due_d >= start_str && due_d <= today_str;

            if (in_window_created || in_window_done || in_window_active_due) && !baseline_due.is_empty() {
                postponed_base += 1;
                if is_postponed {
                    postponed_items += 1;
                }
            }

            if in_window_done {
                if is_postponed {
                    postponed_completed += 1;
                }
                if !baseline_due.is_empty()
                    && !it.completed_at.is_empty()
                    && it.completed_at.as_str() > baseline_due
                {
                    late_completed += 1;
                } else {
                    on_time_completed += 1;
                }
            }
        }

        // 计算当前连续完成天数（若今日暂未完成，从昨日起算以保留既有连胜记录）
        let mut current_streak = 0usize;
        let today_done_cnt = log_by_date
            .get(today_str.as_str())
            .map(|l| l.completed_count)
            .unwrap_or(0);
        let mut cursor = if today_done_cnt > 0 {
            today_naive
        } else {
            today_naive - Duration::days(1)
        };
        for _ in 0..365 {
            let ds = cursor.format("%Y-%m-%d").to_string();
            let done_cnt = log_by_date
                .get(ds.as_str())
                .map(|l| l.completed_count)
                .unwrap_or(0);
            if done_cnt > 0 {
                current_streak += 1;
                cursor -= Duration::days(1);
            } else {
                break;
            }
        }

        Ok(ReviewAnalytics {
            days: span,
            points,
            total_created,
            total_completed,
            on_time_completed,
            late_completed,
            postponed_completed,
            postponed_items,
            postponed_base,
            total_snoozed,
            total_due_shifted,
            overdue_days,
            current_streak,
        })
    }

    // ==================== 标签页记事本（tag_notes 增量读写） ====================

    fn ensure_default_tag_note(&self) -> Result<(), String> {
        let count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM tag_notes WHERE deleted_at = ''",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if count == 0 {
            let now_str = now_local_str();
            let id = new_id("tag");
            self.conn
                .execute(
                    "INSERT INTO tag_notes (id, name, content, sort_order, created_at, updated_at, deleted_at)
                     VALUES (?1, '随记', '', 0, ?2, ?2, '')",
                    params![id, now_str],
                )
                .map_err(|e| format!("初始化默认记事标签失败: {}", e))?;
        }
        Ok(())
    }

    fn load_active_tag_notes(&self) -> Result<Vec<TagNote>, String> {
        self.ensure_default_tag_note()?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, content, sort_order, created_at, updated_at
                 FROM tag_notes
                 WHERE deleted_at = ''
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(TagNote {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    content: row.get(2)?,
                    order: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                    images: Vec::new(),
                })
            })
            .map_err(|e| e.to_string())?;
        let mut notes = Vec::new();
        for r in rows {
            let mut note = r.map_err(|e| e.to_string())?;
            note.images = self.images_of_note(&note.id).map_err(|e| e.to_string())?;
            notes.push(note);
        }
        Ok(notes)
    }

    fn read_saved_active_tag_id(&self) -> String {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'activeNoteTagId'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap_or_default()
    }

    fn write_saved_active_tag_id(&self, id: &str) {
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('activeNoteTagId', ?1)",
            params![id],
        );
    }

    fn build_tag_notes_payload(&self, preferred_active: Option<&str>) -> Result<TagNotesPayload, String> {
        let notes = self.load_active_tag_notes()?;
        let saved = preferred_active
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.read_saved_active_tag_id());
        let active_id = if notes.iter().any(|n| n.id == saved) {
            saved
        } else {
            notes.first().map(|n| n.id.clone()).unwrap_or_default()
        };
        if !active_id.is_empty() {
            self.write_saved_active_tag_id(&active_id);
        }
        Ok(TagNotesPayload { notes, active_id })
    }

    pub fn get_tag_notes(&self) -> Result<TagNotesPayload, String> {
        self.build_tag_notes_payload(None)
    }

    pub fn set_active_tag_note(&self, id: &str) -> Result<(), String> {
        self.write_saved_active_tag_id(id);
        Ok(())
    }

    pub fn create_tag_note(&self, raw_name: String) -> Result<TagNotesPayload, String> {
        let clean = raw_name.trim().trim_start_matches('#').trim().to_string();
        if clean.is_empty() {
            return Err("标签名不能为空".to_string());
        }
        let existing = self.load_active_tag_notes()?;
        if let Some(found) = existing.iter().find(|n| n.name == clean) {
            return self.build_tag_notes_payload(Some(&found.id));
        }

        let max_order = existing.iter().map(|n| n.order).max().unwrap_or(-1);
        let now_str = now_local_str();
        let id = new_id("tag");
        self.conn
            .execute(
                "INSERT INTO tag_notes (id, name, content, sort_order, created_at, updated_at, deleted_at)
                 VALUES (?1, ?2, '', ?3, ?4, ?4, '')",
                params![id, clean, max_order + 1, now_str],
            )
            .map_err(|e| format!("创建标签失败: {}", e))?;
        self.build_tag_notes_payload(Some(&id))
    }

    /// 正文和图摆的位置一起存：图记的是第几行，两样分开存会对不上。`images` 不给就不动图
    pub fn update_tag_note(
        &self,
        id: &str,
        content: String,
        images: Option<Vec<NoteImagePlace>>,
    ) -> Result<String, String> {
        let now_str = now_local_str();
        let save = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute(
                "UPDATE tag_notes SET content = ?1, updated_at = ?2 WHERE id = ?3 AND deleted_at = ''",
                params![content, now_str, id],
            )?;
            if let Some(places) = &images {
                note_images::place(&tx, id, places)?;
            }
            tx.commit()
        };
        save().map_err(|e| format!("保存记事内容失败: {}", e))?;
        Ok(now_str)
    }

    pub fn rename_tag_note(&self, id: &str, raw_name: String) -> Result<TagNotesPayload, String> {
        let clean = raw_name.trim().trim_start_matches('#').trim().to_string();
        if clean.is_empty() {
            return Err("标签名不能为空".to_string());
        }
        let now_str = now_local_str();
        self.conn
            .execute(
                "UPDATE tag_notes SET name = ?1, updated_at = ?2 WHERE id = ?3 AND deleted_at = ''",
                params![clean, now_str, id],
            )
            .map_err(|e| format!("重命名标签失败: {}", e))?;
        self.build_tag_notes_payload(Some(id))
    }

    pub fn delete_tag_note(&self, id: &str) -> Result<TagNotesPayload, String> {
        let existing = self.load_active_tag_notes()?;
        let next_active = existing
            .iter()
            .position(|n| n.id == id)
            .and_then(|idx| {
                if idx + 1 < existing.len() {
                    Some(existing[idx + 1].id.clone())
                } else if idx > 0 {
                    Some(existing[idx - 1].id.clone())
                } else {
                    None
                }
            });
        let now_str = now_local_str();
        self.conn
            .execute(
                "UPDATE tag_notes SET deleted_at = ?1 WHERE id = ?2",
                params![now_str, id],
            )
            .map_err(|e| format!("删除标签失败: {}", e))?;
        self.build_tag_notes_payload(next_active.as_deref())
    }

    pub fn restore_tag_note(&self, id: &str) -> Result<TagNotesPayload, String> {
        self.conn
            .execute(
                "UPDATE tag_notes SET deleted_at = '' WHERE id = ?1",
                params![id],
            )
            .map_err(|e| format!("恢复标签失败: {}", e))?;
        self.build_tag_notes_payload(Some(id))
    }

    pub fn get_tag_note_by_id(&self, id: &str) -> Option<TagNote> {
        self.conn
            .query_row(
                "SELECT id, name, content, sort_order, created_at, updated_at
                 FROM tag_notes WHERE id = ?1 AND deleted_at = ''",
                params![id],
                |row| {
                    Ok(TagNote {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        content: row.get(2)?,
                        order: row.get(3)?,
                        created_at: row.get(4)?,
                        updated_at: row.get(5)?,
                        images: self.images_of_note(id)?,
                    })
                },
            )
            .ok()
    }
}

fn format_compact_stamp_for_export(dt: &str, ref_date: &str) -> String {
    if dt.is_empty() {
        return "--".to_string();
    }
    let d = date_part(dt);
    let hm = dt.split('T').nth(1).unwrap_or("");
    if d == ref_date && !hm.is_empty() {
        hm.to_string()
    } else if d.len() >= 10 {
        format!("{} {}", d[5..10].replace('-', "."), hm).trim().to_string()
    } else {
        dt.to_string()
    }
}

pub fn format_daily_text_from_items(items: &[TodoItem], target_date: &str, exported_at: &str) -> String {
    let mut carryover: Vec<&TodoItem> = Vec::new();
    let mut day_active: Vec<&TodoItem> = Vec::new();
    let mut day_done: Vec<&TodoItem> = Vec::new();
    let mut created_on_day: usize = 0;

    for item in items {
        let c_date = if item.created_date.is_empty() {
            date_part(&item.created_at)
        } else {
            item.created_date.clone()
        };
        let done_date = if item.completed_date.is_empty() {
            date_part(&item.completed_at)
        } else {
            item.completed_date.clone()
        };

        if c_date == target_date {
            created_on_day += 1;
        }

        if done_date == target_date && item.done {
            day_done.push(item);
        } else if c_date == target_date {
            // 当日新建且截至当日未在当日完成
            if !item.done || (!done_date.is_empty() && done_date.as_str() > target_date) {
                day_active.push(item);
            }
        } else if !c_date.is_empty()
            && c_date.as_str() < target_date
            && (!item.done || (!done_date.is_empty() && done_date.as_str() > target_date))
        {
            carryover.push(item);
        }
    }

    carryover.sort_by(|a, b| b.important.cmp(&a.important).then_with(|| a.order.cmp(&b.order)));
    day_active.sort_by(|a, b| b.important.cmp(&a.important).then_with(|| a.order.cmp(&b.order)));
    day_done.sort_by(|a, b| a.completed_at.cmp(&b.completed_at));

    let postponed_in_export = carryover
        .iter()
        .chain(day_active.iter())
        .chain(day_done.iter())
        .filter(|it| {
            let init_due = if it.initial_due_at.is_empty() {
                it.due_at.as_str()
            } else {
                it.initial_due_at.as_str()
            };
            !init_due.is_empty() && !it.due_at.is_empty() && it.due_at.as_str() > init_due
        })
        .count();

    let mut out = String::new();
    out.push_str(&format!("TODOT 每日清单 — {}\n", target_date));
    out.push_str(&format!(
        "导出时间：{}\n",
        exported_at.replace('T', " ")
    ));
    let postpone_suffix = if postponed_in_export > 0 {
        format!(" · 含延期 {}", postponed_in_export)
    } else {
        String::new()
    };
    out.push_str(&format!(
        "统计：当日新建 {} · 当日完成 {} · 历史遗留 {} · 当日未完成 {}{}\n",
        created_on_day,
        day_done.len(),
        carryover.len(),
        day_active.len(),
        postpone_suffix
    ));
    out.push_str("========================================\n");

    let append_group = |buf: &mut String, title: &str, list: &[&TodoItem], mark_done: bool| {
        if list.is_empty() {
            return;
        }
        buf.push_str(&format!("\n【{}】({})\n", title, list.len()));
        for (idx, it) in list.iter().enumerate() {
            let check = if mark_done { "[x]" } else { "[ ]" };
            let imp = if it.important { "[重点] " } else { "" };
            buf.push_str(&format!("{}. {} {}{}\n", idx + 1, check, imp, it.text));

            let start_src = if it.started_at.is_empty() {
                it.created_at.as_str()
            } else {
                it.started_at.as_str()
            };
            let init_due_src = if it.initial_due_at.is_empty() {
                it.due_at.as_str()
            } else {
                it.initial_due_at.as_str()
            };
            let start_s = format_compact_stamp_for_export(start_src, target_date);
            let init_due_s = format_compact_stamp_for_export(init_due_src, target_date);
            let final_due_s = format_compact_stamp_for_export(&it.due_at, target_date);
            let due_tag = if !init_due_src.is_empty() && !it.due_at.is_empty() {
                if it.due_at.as_str() > init_due_src {
                    "（延期）"
                } else if it.due_at.as_str() < init_due_src {
                    "（提前）"
                } else {
                    ""
                }
            } else {
                ""
            };
            let done_s = if mark_done && !it.completed_at.is_empty() {
                let ts = format_compact_stamp_for_export(&it.completed_at, target_date);
                if !init_due_src.is_empty() && it.completed_at.as_str() > init_due_src {
                    format!("{}（超初定）", ts)
                } else {
                    ts
                }
            } else {
                "未完成".to_string()
            };
            buf.push_str(&format!(
                "   时间：开始 {} · 初定预计 {} · 最终预计 {}{} · 实际完成 {}\n",
                start_s, init_due_s, final_due_s, due_tag, done_s
            ));

            let notes = it.notes.trim();
            if !notes.is_empty() {
                buf.push_str("   明细：");
                for (li, line) in notes.lines().enumerate() {
                    if li == 0 {
                        buf.push_str(line);
                        buf.push('\n');
                    } else {
                        buf.push_str(&format!("         {}\n", line));
                    }
                }
            }

            let verify = it.verify_note.trim();
            if !verify.is_empty() {
                buf.push_str("   验证：");
                for (li, line) in verify.lines().enumerate() {
                    if li == 0 {
                        buf.push_str(line);
                        buf.push('\n');
                    } else {
                        buf.push_str(&format!("         {}\n", line));
                    }
                }
            }

            if !it.images.is_empty() || !it.files.is_empty() {
                let mut parts = Vec::new();
                if !it.images.is_empty() {
                    parts.push(format!("{} 张图片", it.images.len()));
                }
                if !it.files.is_empty() {
                    let names: Vec<&str> = it.files.iter().map(|f| f.name.as_str()).collect();
                    parts.push(format!("{} 个文件（{}）", it.files.len(), names.join("、")));
                }
                buf.push_str(&format!("   附件：{}\n", parts.join("，")));
            }
        }
    };

    append_group(&mut out, "历史遗留未完成", &carryover, false);
    append_group(&mut out, "当日未完成", &day_active, false);
    append_group(&mut out, "当日已完成", &day_done, true);

    if carryover.is_empty() && day_active.is_empty() && day_done.is_empty() {
        out.push_str("\n（当日暂无任务记录）\n");
    }

    out
}

#[cfg(test)]
mod export_tests {
    use super::*;

    fn mk(id: &str, text: &str, c_at: &str, due: &str, done: bool, comp: &str, imp: bool) -> TodoItem {
        TodoItem {
            id: id.to_string(),
            text: text.to_string(),
            notes: if id == "2" { "步骤一\n步骤二".to_string() } else { String::new() },
            verify_note: if id == "3" { "线上回归通过\n已同步群里".to_string() } else { String::new() },
            created_at: c_at.to_string(),
            created_date: date_part(c_at),
            started_at: c_at.to_string(),
            initial_due_at: due.to_string(),
            due_at: due.to_string(),
            completed_at: comp.to_string(),
            completed_date: date_part(comp),
            deleted_at: String::new(),
            images: Vec::new(),
            files: Vec::new(),
            done,
            important: imp,
            order: 0,
            recurrence: String::new(),
            recurrence_spawned_id: String::new(),
        }
    }

    #[test]
    fn formats_daily_export_sections_accurately() {
        let mut postponed = mk("1", "遗留任务", "2026-12-23T14:00", "2026-12-25T17:30", false, "", true);
        postponed.initial_due_at = "2026-12-24T17:30".to_string();
        let items = vec![
            postponed,
            mk("2", "今日待办", "2026-12-25T09:30", "2026-12-25T17:30", false, "", false),
            mk("3", "今日已完成", "2026-12-25T10:00", "2026-12-25T12:00", true, "2026-12-25T11:20", false),
        ];
        let txt = format_daily_text_from_items(&items, "2026-12-25", "2026-12-25T15:00");
        assert!(txt.contains("TODOT 每日清单 — 2026-12-25"));
        assert!(txt.contains("含延期 1"));
        assert!(txt.contains("【历史遗留未完成】(1)"));
        assert!(txt.contains("[重点] 遗留任务"));
        assert!(txt.contains("初定预计 12.24 17:30 · 最终预计 17:30（延期） · 实际完成 未完成"));
        assert!(txt.contains("【当日未完成】(1)"));
        assert!(txt.contains("步骤一"));
        assert!(txt.contains("【当日已完成】(1)"));
        assert!(txt.contains("开始 10:00 · 初定预计 12:00 · 最终预计 12:00 · 实际完成 11:20"));
        assert!(txt.contains("验证：线上回归通过"));
        assert!(txt.contains("         已同步群里"));
    }

    #[test]
    fn default_due_rolls_to_tomorrow_after_1730() {
        let before = NaiveDateTime::parse_from_str("2026-12-25T17:29", "%Y-%m-%dT%H:%M").unwrap();
        let exact = NaiveDateTime::parse_from_str("2026-12-25T17:30", "%Y-%m-%dT%H:%M").unwrap();
        let late = NaiveDateTime::parse_from_str("2026-12-25T23:53", "%Y-%m-%dT%H:%M").unwrap();
        assert_eq!(default_due_for_datetime(before), "2026-12-25T17:30");
        assert_eq!(default_due_for_datetime(exact), "2026-12-26T17:30");
        assert_eq!(default_due_for_datetime(late), "2026-12-26T17:30");
    }

    #[test]
    fn tag_notes_table_crud_and_soft_delete_work() {
        let tmp = std::env::temp_dir().join(format!("todot_tag_test_{}.db", new_id("db")));
        let conn = open_and_init_db(&tmp).unwrap();
        let storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        let init = storage.get_tag_notes().unwrap();
        assert_eq!(init.notes.len(), 1);
        assert_eq!(init.notes[0].name, "随记");

        let created = storage.create_tag_note("#私有化".to_string()).unwrap();
        assert_eq!(created.notes.len(), 2);
        let new_id_str = created.active_id.clone();
        assert_eq!(created.notes.iter().find(|n| n.id == new_id_str).unwrap().name, "私有化");

        storage.update_tag_note(&new_id_str, "第一行\n第二行".to_string(), None).unwrap();
        let after_edit = storage.get_tag_note_by_id(&new_id_str).unwrap();
        assert_eq!(after_edit.content, "第一行\n第二行");

        let renamed = storage.rename_tag_note(&new_id_str, "部署记录".to_string()).unwrap();
        assert_eq!(renamed.notes.iter().find(|n| n.id == new_id_str).unwrap().name, "部署记录");

        let after_del = storage.delete_tag_note(&new_id_str).unwrap();
        assert_eq!(after_del.notes.len(), 1);

        let restored = storage.restore_tag_note(&new_id_str).unwrap();
        assert_eq!(restored.notes.len(), 2);
        assert_eq!(restored.active_id, new_id_str);
        assert_eq!(restored.notes.iter().find(|n| n.id == new_id_str).unwrap().content, "第一行\n第二行");

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn incremental_item_update_preserves_attachments_and_persists() {
        let tmp = std::env::temp_dir().join(format!("todot_inc_test_{}.db", new_id("db")));
        let mut conn = open_and_init_db(&tmp).unwrap();
        let mut seed = AppStateData {
            items: vec![TodoItem {
                id: "t_inc_1".to_string(),
                text: "原标题".to_string(),
                notes: "原明细".to_string(),
                verify_note: String::new(),
                created_at: "2026-12-26T09:00".to_string(),
                created_date: "2026-12-26".to_string(),
                started_at: "2026-12-26T09:00".to_string(),
                initial_due_at: "2026-12-26T17:30".to_string(),
                due_at: "2026-12-26T17:30".to_string(),
                completed_at: String::new(),
                completed_date: String::new(),
                deleted_at: String::new(),
                images: vec![ImageAttachment {
                    id: "img_keep".to_string(),
                    name: "demo.png".to_string(),
                    file_name: "img_keep.png".to_string(),
                    mime: "image/png".to_string(),
                    added_at: "2026-12-26T09:01".to_string(),
                }],
                files: vec![FileAttachment {
                    id: "fil_keep".to_string(),
                    name: "spec.pdf".to_string(),
                    file_name: "fil_keep.pdf".to_string(),
                    mime: "application/pdf".to_string(),
                    size_bytes: 1234,
                    added_at: "2026-12-26T09:01".to_string(),
                }],
                done: false,
                important: false,
                order: 0,
                recurrence: String::new(),
                recurrence_spawned_id: String::new(),
            }],
            daily_logs: Vec::new(),
            settings: AppSettings::default(),
        };
        save_state_to_db(&mut conn, &mut seed).unwrap();

        let mut storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: seed,
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        storage
            .update_item(
                "t_inc_1",
                UpdateItemPatch {
                    text: Some("增量新标题".to_string()),
                    notes: Some("增量新明细\n第二行".to_string()),
                    important: Some(true),
                    ..Default::default()
                },
                false,
            )
            .unwrap();

        // 重新从磁盘数据库加载，校验增量更新落盘且原有图片/文件记录完好保留
        let reloaded = load_state_from_db(&storage.conn).unwrap();
        assert_eq!(reloaded.items.len(), 1);
        assert_eq!(reloaded.items[0].text, "增量新标题");
        assert_eq!(reloaded.items[0].notes, "增量新明细\n第二行");
        assert!(reloaded.items[0].important);
        assert_eq!(reloaded.items[0].images.len(), 1);
        assert_eq!(reloaded.items[0].images[0].id, "img_keep");
        assert_eq!(reloaded.items[0].files.len(), 1);
        assert_eq!(reloaded.items[0].files[0].id, "fil_keep");

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn undo_stack_retains_up_to_15_steps_and_restores_in_order() {
        let tmp = std::env::temp_dir().join(format!("todot_undo15_{}.db", new_id("db")));
        let conn = open_and_init_db(&tmp).unwrap();
        let mut storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        // 连续执行 18 次新增操作，栈深度应封顶于 15 步
        for i in 1..=18 {
            storage
                .add_item_with_attachments(
                    format!("任务 {}", i),
                    String::new(),
                    "2026-12-26T17:30".to_string(),
                    Vec::new(),
                    false,
                    "",
                )
                .unwrap();
        }
        assert_eq!(storage.state.items.len(), 18);
        assert_eq!(storage.undo_stack.len(), MAX_UNDO_STEPS);

        // 撤的是待办，后来改的设置不跟着退
        storage
            .update_settings(UpdateSettingsPatch {
                always_on_top: Some(false),
                ..Default::default()
            })
            .unwrap();

        for step in 1..=MAX_UNDO_STEPS {
            let res = storage.undo().unwrap().expect("undo step should exist");
            assert_eq!(res.state.items.len(), 18 - step);
            assert_eq!(res.remaining, MAX_UNDO_STEPS - step);
            assert!(!res.state.settings.always_on_top);
        }
        assert!(storage.undo().unwrap().is_none());

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn backup_data_dir_creates_consistent_db_and_attachment_copy() {
        let root = std::env::temp_dir().join(format!("todot_bk_src_{}", new_id("dir")));
        let dest = std::env::temp_dir().join(format!("todot_bk_dst_{}", new_id("dir")));
        let (images_dir, files_dir, drafts_dir) = ensure_subfolders(&root).unwrap();
        let db_file = root.join(DB_FILENAME);
        let conn = open_and_init_db(&db_file).unwrap();

        fs::write(images_dir.join("pic1.png"), b"PNGDATA").unwrap();
        fs::write(files_dir.join("doc1.txt"), b"DOCDATA").unwrap();
        fs::write(drafts_dir.join("drf1.bin"), b"DRFDATA").unwrap();

        let mut storage = TodoStorage {
            bootstrap_file: root.join("bootstrap.json"),
            data_dir: root.clone(),
            db_file: db_file.clone(),
            images_dir,
            files_dir,
            drafts_dir,
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };
        storage
            .add_item_with_attachments(
                "备份验证任务".to_string(),
                "包含完整内容".to_string(),
                "2026-12-26T17:30".to_string(),
                Vec::new(),
                false,
                "",
            )
            .unwrap();
        storage.create_tag_note("备份标签".to_string()).unwrap();

        let res = storage.backup_data_dir(&dest).unwrap();
        assert_eq!(res.image_count, 1);
        assert_eq!(res.file_count, 1);
        assert_eq!(res.draft_count, 1);
        assert!(res.db_size_bytes > 0);

        let bk_path = PathBuf::from(&res.backup_dir);
        assert!(bk_path.join("todot.db").is_file());
        assert!(bk_path.join("backup_manifest.json").is_file());
        assert_eq!(fs::read(bk_path.join("images/pic1.png")).unwrap(), b"PNGDATA");
        assert_eq!(fs::read(bk_path.join("files/doc1.txt")).unwrap(), b"DOCDATA");
        assert_eq!(fs::read(bk_path.join("drafts/drf1.bin")).unwrap(), b"DRFDATA");

        // 打开备份出的独立 SQLite 数据库，校验数据完整可读
        let bk_conn = open_and_init_db(&bk_path.join("todot.db")).unwrap();
        let loaded = load_state_from_db(&bk_conn).unwrap();
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].text, "备份验证任务");
        drop(bk_conn);

        drop(storage);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn recurrence_next_due_handles_daily_weekdays_and_weekly_overdue() {
        // 2026-12-25 是周五
        let fri = NaiveDateTime::parse_from_str("2026-12-25T16:00", "%Y-%m-%dT%H:%M").unwrap();
        assert_eq!(
            compute_next_recurrence_due("2026-12-25T17:30", "daily", fri).as_deref(),
            Some("2026-12-26T17:30")
        );
        // 工作日：周五完成后自动跳过周六周日到下周一 2026-12-28
        assert_eq!(
            compute_next_recurrence_due("2026-12-25T17:30", "weekdays", fri).as_deref(),
            Some("2026-12-28T17:30")
        );
        // 每周：即使原截止日是周二 12-15（严重过期），在周五 12-25 完成仍保留周二并跳到下周二 12-29
        assert_eq!(
            compute_next_recurrence_due("2026-12-15T10:00", "weekly", fri).as_deref(),
            Some("2026-12-29T10:00")
        );
        assert_eq!(
            compute_next_recurrence_due("2026-12-25T17:30", "none", fri),
            None
        );
    }

    #[test]
    fn completing_recurring_item_spawns_next_once_and_undo_reverts_both() {
        let tmp = std::env::temp_dir().join(format!("todot_recur_{}.db", new_id("db")));
        let conn = open_and_init_db(&tmp).unwrap();
        let mut storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        let st = storage
            .add_item_with_attachments(
                "每日站会复盘".to_string(),
                "核对阻塞项".to_string(),
                "2026-12-26T17:30".to_string(),
                Vec::new(),
                false,
                "",
            )
            .unwrap();
        let orig_id = st.items[0].id.clone();
        storage
            .update_item(
                &orig_id,
                UpdateItemPatch {
                    important: Some(true),
                    recurrence: Some("daily".to_string()),
                    ..Default::default()
                },
                true,
            )
            .unwrap();

        // 勾选完成 -> 自动生成下一期
        let after_done = storage.toggle_done(&orig_id).unwrap();
        assert_eq!(after_done.items.len(), 2);
        let orig = after_done.items.iter().find(|x| x.id == orig_id).unwrap();
        assert!(orig.done);
        assert!(!orig.recurrence_spawned_id.is_empty());
        let spawned = after_done
            .items
            .iter()
            .find(|x| x.id == orig.recurrence_spawned_id)
            .unwrap();
        assert!(!spawned.done);
        assert_eq!(spawned.text, "每日站会复盘");
        assert_eq!(spawned.notes, "核对阻塞项");
        assert_eq!(spawned.recurrence, "daily");
        assert!(spawned.important);

        // 反复取消勾选并再次完成，不应重复生成第 3 条
        storage.toggle_done(&orig_id).unwrap();
        let after_redone = storage.toggle_done(&orig_id).unwrap();
        assert_eq!(after_redone.items.len(), 2);

        // 撤销 3 步（重勾 -> 取消勾 -> 首次勾选），恢复到未完成且仅 1 条状态
        storage.undo().unwrap();
        storage.undo().unwrap();
        let reverted = storage.undo().unwrap().unwrap().state;
        assert_eq!(reverted.items.len(), 1);
        assert!(!reverted.items[0].done);

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn quick_draft_keeps_ignored_words_and_commits_important_recurring_item() {
        let tmp = std::env::temp_dir().join(format!("todot_quickparse_{}.db", new_id("db")));
        let conn = open_and_init_db(&tmp).unwrap();
        let mut storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        storage
            .save_quick_draft_fields(
                "每周一上午十点 明天会更好 !".to_string(),
                "2026-12-28T10:00".to_string(),
                false,
                vec!["date:明天".to_string()],
            )
            .unwrap();
        assert_eq!(storage.get_quick_draft().ignored, vec!["date:明天".to_string()]);

        // 旧版本写下的草稿没有 ignored 字段，仍应能读出
        let legacy: QuickDraft = serde_json::from_str(r#"{"text":"旧草稿","dueAt":""}"#).unwrap();
        assert!(legacy.ignored.is_empty());

        let st = storage
            .commit_quick_draft(
                "明天会更好".to_string(),
                String::new(),
                "2026-12-28T10:00".to_string(),
                true,
                "weekly",
            )
            .unwrap();
        assert_eq!(st.items.len(), 1);
        assert!(st.items[0].important);
        assert_eq!(st.items[0].recurrence, "weekly");
        assert!(storage.get_quick_draft().text.is_empty());
        assert!(storage.get_quick_draft().ignored.is_empty());

        // 已落盘，且一步撤销就能整条收回
        let (important, recurrence): (i64, String) = storage
            .conn
            .query_row("SELECT important, recurrence FROM items", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((important, recurrence.as_str()), (1, "weekly"));
        assert_eq!(storage.undo_stack.len(), 1);
        assert!(storage.undo().unwrap().unwrap().state.items.is_empty());

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn review_analytics_aggregates_daily_logs_and_events() {
        let tmp = std::env::temp_dir().join(format!("todot_review_{}.db", new_id("db")));
        let mut conn = open_and_init_db(&tmp).unwrap();
        let today_str = today_date_str();
        let yest_str = (Local::now().date_naive() - Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();

        let mut seed = AppStateData {
            items: vec![
                TodoItem {
                    id: "rv_1".to_string(),
                    text: "准时完成的任务".to_string(),
                    notes: String::new(),
                    verify_note: String::new(),
                    created_at: format!("{}T09:00", today_str),
                    created_date: today_str.clone(),
                    started_at: format!("{}T09:00", today_str),
                    initial_due_at: format!("{}T17:30", today_str),
                    due_at: format!("{}T17:30", today_str),
                    completed_at: format!("{}T15:00", today_str),
                    completed_date: today_str.clone(),
                    deleted_at: String::new(),
                    images: Vec::new(),
                    files: Vec::new(),
                    done: true,
                    important: false,
                    order: 0,
                    recurrence: String::new(),
                    recurrence_spawned_id: String::new(),
                },
                TodoItem {
                    id: "rv_2".to_string(),
                    text: "延期后完成的任务（超过初定但早于最终预计）".to_string(),
                    notes: String::new(),
                    verify_note: String::new(),
                    created_at: format!("{}T09:00", yest_str),
                    created_date: yest_str.clone(),
                    started_at: format!("{}T09:00", yest_str),
                    initial_due_at: format!("{}T12:00", yest_str),
                    due_at: format!("{}T18:00", yest_str),
                    completed_at: format!("{}T16:00", yest_str),
                    completed_date: yest_str.clone(),
                    deleted_at: String::new(),
                    images: Vec::new(),
                    files: Vec::new(),
                    done: true,
                    important: false,
                    order: 1,
                    recurrence: String::new(),
                    recurrence_spawned_id: String::new(),
                },
            ],
            daily_logs: Vec::new(),
            settings: AppSettings::default(),
        };
        save_state_to_db(&mut conn, &mut seed).unwrap();
        append_event(&conn, "rv_1", "snoozed", "15m");
        append_event(&conn, "rv_1", "due_changed", "2026-12-26T18:00");

        let mut storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: seed,
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        let rev = storage.get_review_analytics(7).unwrap();
        assert_eq!(rev.days, 7);
        assert_eq!(rev.points.len(), 7);
        assert_eq!(rev.points.last().unwrap().date, today_str);
        assert_eq!(rev.total_created, 2);
        assert_eq!(rev.total_completed, 2);
        assert_eq!(rev.on_time_completed, 1);
        assert_eq!(rev.late_completed, 1);
        assert_eq!(rev.postponed_completed, 1);
        assert_eq!(rev.postponed_items, 1);
        assert_eq!(rev.postponed_base, 2);
        assert_eq!(rev.total_snoozed, 1);
        assert_eq!(rev.total_due_shifted, 1);
        assert_eq!(rev.current_streak, 2);

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn four_timestamps_preserve_initial_due_and_allow_manual_start_and_calibration() {
        let tmp = std::env::temp_dir().join(format!("todot_4ts_{}.db", new_id("db")));
        let conn = open_and_init_db(&tmp).unwrap();
        let mut storage = TodoStorage {
            bootstrap_file: tmp.clone(),
            data_dir: tmp.parent().unwrap().to_path_buf(),
            db_file: tmp.clone(),
            images_dir: tmp.parent().unwrap().to_path_buf(),
            files_dir: tmp.parent().unwrap().to_path_buf(),
            drafts_dir: tmp.parent().unwrap().to_path_buf(),
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        let init_due = day_at_str(2, 17, 30);
        let postponed_due = day_at_str(4, 17, 30);
        let expected_snoozed = day_at_str(4, 18, 30);
        let st = storage
            .add_item_with_attachments(
                "四时间点追踪测试".to_string(),
                String::new(),
                init_due.clone(),
                Vec::new(),
                false,
                "",
            )
            .unwrap();
        let item_id = st.items[0].id.clone();
        assert_eq!(st.items[0].started_at, st.items[0].created_at);
        assert_eq!(st.items[0].initial_due_at, init_due);
        assert_eq!(st.items[0].due_at, init_due);

        // 修改最终预计完成时间（延期）-> 初定预计必须保持不变
        let after_postpone = storage
            .update_item(
                &item_id,
                UpdateItemPatch {
                    due_at: Some(postponed_due.clone()),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        assert_eq!(after_postpone.items[0].initial_due_at, init_due);
        assert_eq!(after_postpone.items[0].due_at, postponed_due);

        // 提醒延后（snooze）同样不得覆盖初定预计
        let after_snooze = storage.snooze_item(&item_id, 60).unwrap();
        assert_eq!(after_snooze.items[0].initial_due_at, init_due);
        assert_eq!(after_snooze.items[0].due_at, expected_snoozed);

        // 手动调整开始时间 -> created_at 保持不变，started_at 落盘
        let orig_created = after_snooze.items[0].created_at.clone();
        storage
            .update_item(
                &item_id,
                UpdateItemPatch {
                    started_at: Some("2026-12-26T08:30".to_string()),
                    ..Default::default()
                },
                true,
            )
            .unwrap();

        let reloaded = load_state_from_db(&storage.conn).unwrap();
        assert_eq!(reloaded.items[0].created_at, orig_created);
        assert_eq!(reloaded.items[0].started_at, "2026-12-26T08:30");
        assert_eq!(reloaded.items[0].initial_due_at, init_due);
        assert_eq!(reloaded.items[0].due_at, expected_snoozed);

        drop(storage);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn migration_backfills_started_at_and_initial_due_at_from_events() {
        let tmp = std::env::temp_dir().join(format!("todot_mig_4ts_{}.db", new_id("db")));
        // 模拟旧版本数据库（不含 started_at 和 initial_due_at 列）
        {
            let raw = Connection::open(&tmp).unwrap();
            raw.execute_batch(
                "
                CREATE TABLE items (
                    id TEXT PRIMARY KEY,
                    text TEXT NOT NULL,
                    notes TEXT NOT NULL DEFAULT '',
                    verify_note TEXT NOT NULL DEFAULT '',
                    due_at TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL,
                    created_date TEXT NOT NULL DEFAULT '',
                    completed_at TEXT NOT NULL DEFAULT '',
                    completed_date TEXT NOT NULL DEFAULT '',
                    deleted_at TEXT NOT NULL DEFAULT '',
                    done INTEGER NOT NULL DEFAULT 0,
                    important INTEGER NOT NULL DEFAULT 0,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    recurrence TEXT NOT NULL DEFAULT '',
                    recurrence_spawned_id TEXT NOT NULL DEFAULT ''
                );
                CREATE TABLE item_events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    item_id TEXT NOT NULL,
                    event_type TEXT NOT NULL,
                    event_date TEXT NOT NULL,
                    event_at TEXT NOT NULL,
                    payload TEXT NOT NULL DEFAULT ''
                );
                INSERT INTO items (id, text, due_at, created_at, created_date, sort_order)
                VALUES
                    ('t_ev', '有事件记录的延期旧任务', '2026-12-28T17:30', '2026-12-25T14:00', '2026-12-25', 0),
                    ('t_no_ev', '无事件记录的旧任务', '2026-12-26T17:30', '2026-12-26T09:00', '2026-12-26', 1);
                INSERT INTO item_events (item_id, event_type, event_date, event_at, payload)
                VALUES
                    ('t_ev', 'created', '2026-12-25', '2026-12-25T14:00', '2026-12-25T17:30'),
                    ('t_ev', 'due_changed', '2026-12-27', '2026-12-27T10:00', '2026-12-28T17:30');
                ",
            )
            .unwrap();
        }

        let conn = open_and_init_db(&tmp).unwrap();
        let loaded = load_state_from_db(&conn).unwrap();
        assert_eq!(loaded.items.len(), 2);

        let ev_item = loaded.items.iter().find(|x| x.id == "t_ev").unwrap();
        assert_eq!(ev_item.started_at, "2026-12-25T14:00");
        assert_eq!(ev_item.initial_due_at, "2026-12-25T17:30");
        assert_eq!(ev_item.due_at, "2026-12-28T17:30");

        let no_ev = loaded.items.iter().find(|x| x.id == "t_no_ev").unwrap();
        assert_eq!(no_ev.started_at, "2026-12-26T09:00");
        assert_eq!(no_ev.initial_due_at, "2026-12-26T17:30");
        assert_eq!(no_ev.due_at, "2026-12-26T17:30");

        drop(conn);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn complete_with_verify_saves_note_attachments_recurrence_and_single_step_undo() {
        let dir = std::env::temp_dir().join(format!("todot_verify_test_{}", new_id("dir")));
        let (images_dir, files_dir, drafts_dir) = ensure_subfolders(&dir).unwrap();
        let db_file = dir.join(DB_FILENAME);
        let conn = open_and_init_db(&db_file).unwrap();
        let mut storage = TodoStorage {
            bootstrap_file: dir.join("bootstrap.txt"),
            data_dir: dir.clone(),
            db_file: db_file.clone(),
            images_dir,
            files_dir,
            drafts_dir,
            conn,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        };

        let st = storage
            .add_item_with_attachments(
                "周报汇总".to_string(),
                "整理本周进度".to_string(),
                "2026-12-28T17:30".to_string(),
                vec![],
                true,
                "weekly",
            )
            .unwrap();
        let item_id = st.items[0].id.clone();

        // 开启必填校验时，空结论且无附件必须被拦截
        storage
            .update_settings(UpdateSettingsPatch {
                verify_on_complete: Some("important".to_string()),
                verify_required: Some(true),
                update_check_enabled: Some(false),
                skipped_update: Some("0.4.0".to_string()),
                ..Default::default()
            })
            .unwrap();
        let err = storage
            .complete_item_with_verify(&item_id, "   ".to_string(), vec![])
            .unwrap_err();
        assert!(err.contains("验证结果"));

        // 填入验证结论 + 凭证文件后原子完成，并生成下一期（下一期 verify_note 必须为空）
        let proof = PendingAttachmentInput {
            kind: "file".to_string(),
            name: "report.txt".to_string(),
            mime: "text/plain".to_string(),
            source_path: None,
            data_url: Some(format!("data:text/plain;base64,{}", BASE64.encode(b"verified ok"))),
        };
        let done_st = storage
            .complete_item_with_verify(&item_id, "已发出并核对所有数据".to_string(), vec![proof])
            .unwrap();
        assert_eq!(done_st.items.len(), 2);
        let finished = done_st.items.iter().find(|x| x.id == item_id).unwrap();
        assert!(finished.done);
        assert_eq!(finished.verify_note, "已发出并核对所有数据");
        assert_eq!(finished.files.len(), 1);
        let spawned = done_st
            .items
            .iter()
            .find(|x| x.id == finished.recurrence_spawned_id)
            .unwrap();
        assert!(!spawned.done);
        assert!(spawned.verify_note.is_empty());

        // 重载数据库确认 verify_note 与配置均完整持久化
        let reloaded = load_state_from_db(&storage.conn).unwrap();
        assert_eq!(reloaded.settings.verify_on_complete, "important");
        assert!(reloaded.settings.verify_required);
        assert!(!reloaded.settings.update_check_enabled);
        assert_eq!(reloaded.settings.skipped_update, "0.4.0");
        let reloaded_item = reloaded.items.iter().find(|x| x.id == item_id).unwrap();
        assert_eq!(reloaded_item.verify_note, "已发出并核对所有数据");
        assert_eq!(reloaded_item.files.len(), 1);

        // 单步撤销同时回滚完成态、验证结论、凭证附件及自动生成的下一期
        let undone = storage.undo().unwrap().unwrap();
        assert_eq!(undone.state.items.len(), 1);
        let reverted = &undone.state.items[0];
        assert!(!reverted.done);
        assert!(reverted.verify_note.is_empty());
        assert!(reverted.files.is_empty());

        drop(storage);
        let _ = fs::remove_dir_all(&dir);
    }
}
