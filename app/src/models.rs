use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hotkey::HotkeySlot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageAttachment {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub mime: String,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileAttachment {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub mime: String,
    #[serde(default)]
    pub size_bytes: u64,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub verify_note: String,
    pub created_at: String,
    #[serde(default)]
    pub created_date: String,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub initial_due_at: String,
    #[serde(default)]
    pub due_at: String,
    #[serde(default)]
    pub completed_at: String,
    #[serde(default)]
    pub completed_date: String,
    #[serde(default)]
    pub deleted_at: String,
    #[serde(default)]
    pub images: Vec<ImageAttachment>,
    #[serde(default)]
    pub files: Vec<FileAttachment>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub important: bool,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub recurrence: String,
    #[serde(default)]
    pub recurrence_spawned_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailySummary {
    pub date: String,
    pub created_count: usize,
    pub completed_count: usize,
    pub carryover_count: usize,
    pub overdue_count: usize,
    pub pending_count: usize,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDayPoint {
    pub date: String,
    pub created_count: usize,
    pub completed_count: usize,
    pub carryover_count: usize,
    pub overdue_count: usize,
    pub pending_count: usize,
    pub snoozed_count: usize,
    pub due_shifted_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewAnalytics {
    pub days: u32,
    pub points: Vec<ReviewDayPoint>,
    pub total_created: usize,
    pub total_completed: usize,
    pub on_time_completed: usize,
    pub late_completed: usize,
    pub postponed_completed: usize,
    pub postponed_items: usize,
    pub postponed_base: usize,
    pub total_snoozed: usize,
    pub total_due_shifted: usize,
    pub overdue_days: usize,
    pub current_streak: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub always_on_top: bool,
    #[serde(default = "default_true")]
    pub translucent: bool,
    #[serde(default)]
    pub shaded: bool,
    #[serde(default)]
    pub done_collapsed: bool,
    #[serde(default = "default_true")]
    pub hotkey_enabled: bool,
    #[serde(default = "default_hotkey")]
    pub quick_add_hotkey: String,
    #[serde(default = "default_true")]
    pub summon_enabled: bool,
    #[serde(default = "default_summon_hotkey")]
    pub summon_hotkey: String,
    /// 窗口里的快捷键，只存改过的：动作 -> 组合，空串是停用（默认值在 ui/keys.js）
    #[serde(default)]
    pub window_keys: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub overdue_alert_enabled: bool,
    #[serde(default = "default_true")]
    pub overdue_alert_sound: bool,
    /// 完成未完成待办时是否弹出验证收尾框："all"（全部）| "important"（仅重点）| "off"（关闭）
    #[serde(default = "default_verify_mode")]
    pub verify_on_complete: String,
    /// 弹出验证收尾框时，是否必须填写验证结论或附凭证附件才允许确认完成
    #[serde(default)]
    pub verify_required: bool,
    /// 有新版时在清单上提醒；关掉就不再自己去问 GitHub
    #[serde(default = "default_true")]
    pub update_check_enabled: bool,
    /// 说过不用再提醒的那一版，如 "0.4.0"
    #[serde(default)]
    pub skipped_update: String,
    #[serde(default = "default_true")]
    pub edge_dock_enabled: bool,
    #[serde(default = "default_dock_edge")]
    pub dock_edge: String,
    /// macOS 的屏边墨痕停在哪一截：0 为左 / 上端，1 为右 / 下端
    #[serde(default)]
    pub dock_along: Option<f64>,
    #[serde(default = "default_win_width")]
    pub window_width: f64,
    #[serde(default = "default_win_height")]
    pub window_height: f64,
    #[serde(default)]
    pub main_draft_text: String,
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
    /// 上面两个数是不是系统的点；早先的 macOS 版记的是物理像素，几块屏缩放不同时对不上
    #[serde(default)]
    pub window_points: bool,
}

fn default_theme() -> String {
    "graphite".to_string()
}

fn default_hotkey() -> String {
    HotkeySlot::QuickAdd.default_shortcut().to_string()
}

fn default_summon_hotkey() -> String {
    HotkeySlot::Summon.default_shortcut().to_string()
}

fn default_dock_edge() -> String {
    "none".to_string()
}

fn default_win_width() -> f64 {
    340.0
}

fn default_win_height() -> f64 {
    580.0
}

fn default_true() -> bool {
    true
}

fn default_verify_mode() -> String {
    "all".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            always_on_top: true,
            translucent: true,
            shaded: false,
            done_collapsed: false,
            hotkey_enabled: true,
            quick_add_hotkey: default_hotkey(),
            summon_enabled: true,
            summon_hotkey: default_summon_hotkey(),
            window_keys: BTreeMap::new(),
            overdue_alert_enabled: true,
            overdue_alert_sound: true,
            verify_on_complete: default_verify_mode(),
            verify_required: false,
            update_check_enabled: true,
            skipped_update: String::new(),
            edge_dock_enabled: true,
            dock_edge: default_dock_edge(),
            dock_along: None,
            window_width: default_win_width(),
            window_height: default_win_height(),
            main_draft_text: String::new(),
            window_x: None,
            window_y: None,
            window_points: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateData {
    pub items: Vec<TodoItem>,
    #[serde(default)]
    pub daily_logs: Vec<DailySummary>,
    #[serde(default)]
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub db_dir: String,
    pub db_file: String,
    pub default_dir: String,
    pub is_default: bool,
    pub db_size_bytes: u64,
    pub image_count: usize,
    pub file_count: usize,
    pub days_recorded: usize,
    pub total_events: i64,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchDirResult {
    pub state: AppStateData,
    pub storage: StorageInfo,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub state: AppStateData,
    pub remaining: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub backup_dir: String,
    pub folder_name: String,
    pub db_size_bytes: u64,
    pub image_count: usize,
    pub file_count: usize,
    pub draft_count: usize,
    pub total_bytes: u64,
    pub created_at: String,
}

/// 剪贴板解析结果（用于主页暂存或明细页直接贴入）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardStagedItem {
    pub kind: String, // "image" | "file"
    pub name: String,
    pub mime: String,
    pub size_bytes: u64,
    /// 本地源路径（资源管理器 / Finder 复制的文件）
    pub source_path: Option<String>,
    /// 剪贴板内存截图的 base64 dataUrl
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAttachmentInput {
    pub kind: String, // "image" | "file"
    pub name: String,
    pub mime: String,
    pub source_path: Option<String>,
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItemPatch {
    pub text: Option<String>,
    pub notes: Option<String>,
    pub verify_note: Option<String>,
    pub started_at: Option<String>,
    pub initial_due_at: Option<String>,
    pub due_at: Option<String>,
    pub done: Option<bool>,
    pub important: Option<bool>,
    pub recurrence: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub enabled: bool,
    pub shortcut: String,
    pub active: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatuses {
    pub quick_add: HotkeyStatus,
    pub summon: HotkeyStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyUpdateResult {
    pub state: AppStateData,
    pub hotkeys: HotkeyStatuses,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertTaskItem {
    pub id: String,
    pub text: String,
    pub due_at: String,
    pub notes: String,
    pub important: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertPayload {
    pub preview: bool,
    pub sound: bool,
    pub items: Vec<AlertTaskItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftAttachment {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub mime: String,
    #[serde(default)]
    pub size_bytes: u64,
    pub staged_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_data_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickDraft {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub due_at: String,
    #[serde(default)]
    pub important: bool,
    /// 输入识别里被用户叉掉的词（`kind:原文`），重新打开草稿时不再识别
    #[serde(default)]
    pub ignored: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<DraftAttachment>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagNote {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub order: i32,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub images: Vec<NoteImage>,
}

/// 记事本里摆着的一张图。`line` 是它钉着的那一行（从 0 数），`x`、`dy` 是离那一行左上角多远
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteImage {
    pub id: String,
    pub file_name: String,
    pub name: String,
    pub mime: String,
    /// 图自己的大小
    pub pic_w: i64,
    pub pic_h: i64,
    pub line: i64,
    pub x: f64,
    pub dy: f64,
    /// 摆出来多宽，高按比例来
    pub width: f64,
    /// 复制成 Markdown 链接时用的地址
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteImagePlace {
    pub id: String,
    pub pic_w: i64,
    pub pic_h: i64,
    pub line: i64,
    pub x: f64,
    pub dy: f64,
    pub width: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagNotesPayload {
    pub notes: Vec<TagNote>,
    pub active_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsPatch {
    pub theme: Option<String>,
    pub always_on_top: Option<bool>,
    pub translucent: Option<bool>,
    pub shaded: Option<bool>,
    pub done_collapsed: Option<bool>,
    pub hotkey_enabled: Option<bool>,
    pub quick_add_hotkey: Option<String>,
    pub summon_enabled: Option<bool>,
    pub summon_hotkey: Option<String>,
    pub window_keys: Option<BTreeMap<String, String>>,
    pub overdue_alert_enabled: Option<bool>,
    pub overdue_alert_sound: Option<bool>,
    pub verify_on_complete: Option<String>,
    pub verify_required: Option<bool>,
    pub update_check_enabled: Option<bool>,
    pub skipped_update: Option<String>,
    pub edge_dock_enabled: Option<bool>,
    pub dock_edge: Option<String>,
    pub window_width: Option<f64>,
    pub window_height: Option<f64>,
    pub main_draft_text: Option<String>,
}
