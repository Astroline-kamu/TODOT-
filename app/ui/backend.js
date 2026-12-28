/**
 * 清序 Rust 桌面端 — Tauri v2 IPC 数据桥接层
 * 直接调用 Rust 原生命令持久化到本地磁盘 (%APPDATA%\ClearDo\tasks.json + images\)。
 */

(function (global) {
  'use strict';

  function pad2(n) {
    return String(n).padStart(2, '0');
  }

  function toLocalInputValue(date) {
    return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}T${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  }

  function offsetDate(hoursOffset = 0, fixedHour = null, fixedMin = 0, daysOffset = 0) {
    const d = new Date();
    if (daysOffset) d.setDate(d.getDate() + daysOffset);
    if (fixedHour !== null) {
      d.setHours(fixedHour, fixedMin, 0, 0);
    } else if (hoursOffset) {
      d.setTime(d.getTime() + hoursOffset * 3600 * 1000);
    }
    return toLocalInputValue(d);
  }

  function hasTauri() {
    return Boolean(global.__TAURI__ && global.__TAURI__.core && typeof global.__TAURI__.core.invoke === 'function');
  }

  function invoke(cmd, args = {}) {
    return global.__TAURI__.core.invoke(cmd, args);
  }

  class TauriTodoBridge {
    constructor() {
      this._imageCache = new Map();
    }

    isNative() {
      return hasTauri();
    }

    async getState() {
      return invoke('get_state');
    }

    async getStorageInfo() {
      return invoke('get_storage_info');
    }

    async setDataDir(dir) {
      this._imageCache.clear();
      return invoke('set_data_dir', { dir });
    }

    async resetDataDir() {
      this._imageCache.clear();
      return invoke('reset_data_dir');
    }

    async pickDataDir() {
      return invoke('pick_data_dir');
    }

    async openDataDir() {
      return invoke('open_data_dir');
    }

    async backupDataDir() {
      return invoke('backup_data_dir');
    }

    async openLastBackupDir() {
      return invoke('open_last_backup_dir');
    }

    async readClipboardAttachments() {
      return invoke('read_clipboard_attachments');
    }

    async getVersion() {
      return global.__TAURI__.app.getVersion();
    }

    async openLink(url) {
      return invoke('open_link', { url });
    }

    async openAttachment(kind, fileName) {
      return invoke('open_attachment', { kind, fileName });
    }

    async add({ text, notes = '', dueAt = '', attachments = [], important = false, recurrence = '' }) {
      return invoke('add_item', { text, notes, dueAt, attachments, important, recurrence });
    }

    async addAttachments(itemId, attachments) {
      return invoke('add_attachments', { itemId, attachments });
    }

    async update(id, patch, recordUndo = false) {
      return invoke('update_item', { id, patch, recordUndo });
    }

    async toggleDone(id) {
      return invoke('toggle_done', { id });
    }

    async completeWithVerify(id, verifyNote = '', attachments = []) {
      return invoke('complete_item_with_verify', { id, verifyNote, attachments });
    }

    async toggleImportant(id) {
      return invoke('toggle_important', { id });
    }

    async remove(id) {
      return invoke('remove_item', { id });
    }

    async reorder(draggedId, targetId) {
      return invoke('reorder_items', { draggedId, targetId });
    }

    async removeImage(itemId, imageId) {
      return invoke('remove_image', { itemId, imageId });
    }

    async removeFile(itemId, fileId) {
      return invoke('remove_file', { itemId, fileId });
    }

    async readImage(imgMeta) {
      if (!imgMeta || !imgMeta.fileName) return '';
      if (this._imageCache.has(imgMeta.fileName)) {
        return this._imageCache.get(imgMeta.fileName);
      }
      const dataUrl = await invoke('read_image', {
        kind: imgMeta.kind || 'image',
        fileName: imgMeta.fileName,
        mime: imgMeta.mime || 'image/jpeg'
      });
      this._imageCache.set(imgMeta.fileName, dataUrl);
      return dataUrl;
    }

    /**
     * 看大图：全屏的看图窗口，哪儿的图都走这里。
     * image 给 fileName（存好的）或 dataUrl（还没存的）；给了 onRemove，那边才有“删除”
     */
    async viewImage(image, onRemove = null) {
      const { kind = 'image', fileName = '', name = '', mime = '', dataUrl = '' } = image;
      global.__todotViewerRemove = onRemove;
      return invoke('open_image_viewer', { image: { kind, fileName, name, mime, dataUrl, removable: Boolean(onRemove) } });
    }

    async undo() {
      return invoke('undo_action');
    }

    async updateSettings(patch) {
      return invoke('update_settings', { patch });
    }

    async getHotkeyStatus() {
      return invoke('get_hotkey_status');
    }

    async setGlobalHotkey(slot, enabled, shortcut) {
      return invoke('set_global_hotkey', { slot, enabled, shortcut });
    }

    async finishQuickAdd(restoreWindow = true) {
      return invoke('finish_quick_add', { restoreWindow });
    }

    async setHotkeyRecording(recording) {
      return invoke('set_hotkey_recording', { recording });
    }

    async previewOverdueAlert() {
      return invoke('preview_overdue_alert');
    }

    async startDrag() {
      return invoke('start_drag');
    }

    async dragFromMaximized(grabRatio, grabOffsetY) {
      return invoke('drag_from_maximized', { grabRatio, grabOffsetY });
    }

    async startResize(direction) {
      const map = {
        nw: 'NorthWest',
        ne: 'NorthEast',
        sw: 'SouthWest',
        se: 'SouthEast',
        n: 'North',
        s: 'South',
        e: 'East',
        w: 'West'
      };
      const tauriDir = map[direction];
      if (
        tauriDir &&
        global.__TAURI__ &&
        global.__TAURI__.window &&
        typeof global.__TAURI__.window.getCurrentWindow === 'function'
      ) {
        try {
          return await global.__TAURI__.window.getCurrentWindow().startResizeDragging(tauriDir);
        } catch (_e) {}
      }
      return invoke('start_resize', { direction });
    }

    async resetWindowSize() {
      return invoke('reset_window_size');
    }

    async toggleMaximize() {
      return invoke('toggle_maximize');
    }

    async setDockEditing(editing) {
      return invoke('set_dock_editing', { editing });
    }

    async setDockHover(hovered) {
      return invoke('set_dock_hover', { hovered });
    }

    async saveMainDraft(text) {
      return invoke('save_main_draft', { text });
    }

    async openSpotlight() {
      return invoke('open_spotlight');
    }

    async getAutostartStatus() {
      return invoke('get_autostart_status');
    }

    async setAutostart(enabled) {
      return invoke('set_autostart', { enabled });
    }

    async getDailyExportText(date = '') {
      return invoke('get_daily_export_text', { date: date || null });
    }

    async getReviewAnalytics(days = 7) {
      return invoke('get_review_analytics', { days });
    }

    async exportDailyText(date = '') {
      return invoke('export_daily_text', { date: date || null });
    }

    async getTagNotes() {
      return invoke('get_tag_notes');
    }

    async setActiveTagNote(id) {
      return invoke('set_active_tag_note', { id });
    }

    async createTagNote(name) {
      return invoke('create_tag_note', { name });
    }

    /** 正文和图摆的位置一起存 */
    async updateTagNoteContent(id, content, images) {
      return invoke('update_tag_note_content', { id, content, images });
    }

    async addNoteImage(noteId, image) {
      return invoke('add_note_image', { noteId, image });
    }

    /** 贴回来的图：文件还在就给这一页再记一条，不在了返回空 */
    async adoptNoteImage(noteId, fileName) {
      return invoke('adopt_note_image', { noteId, fileName });
    }

    async renameTagNote(id, name) {
      return invoke('rename_tag_note', { id, name });
    }

    async deleteTagNote(id) {
      return invoke('delete_tag_note', { id });
    }

    async restoreTagNote(id) {
      return invoke('restore_tag_note', { id });
    }

    async exportTagNoteText(id, content) {
      return invoke('export_tag_note_text', { id, content });
    }

    async hideToTray() {
      return invoke('hide_to_tray');
    }
  }

  function isPastEveningCutoff(now = new Date()) {
    return now.getHours() > 17 || (now.getHours() === 17 && now.getMinutes() >= 30);
  }

  function defaultDueValue() {
    return offsetDate(0, 17, 30, isPastEveningCutoff() ? 1 : 0);
  }

  function shiftLocalDateTime(baseStr, deltaMinutes) {
    let dt = null;
    if (baseStr && baseStr.includes('T')) {
      const [dp, tp] = baseStr.split('T');
      const [y, m, d] = dp.split('-').map(Number);
      const [hh, mm] = tp.split(':').map(Number);
      if (y && m && d) dt = new Date(y, m - 1, d, hh || 0, mm || 0, 0, 0);
    }
    if (!dt) {
      dt = new Date();
      dt.setHours(17, 30, 0, 0);
    }
    if (deltaMinutes % 1440 === 0) {
      dt.setDate(dt.getDate() + deltaMinutes / 1440);
    } else {
      dt.setTime(dt.getTime() + deltaMinutes * 60 * 1000);
    }
    return toLocalInputValue(dt);
  }

  global.TodoTimeUtils = { pad2, toLocalInputValue, offsetDate, defaultDueValue, shiftLocalDateTime };
  global.TodoStore = new TauriTodoBridge();
})(window);
