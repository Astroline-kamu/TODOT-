/**
 * 清序 Rust 桌面端 — 前端交互控制器
 * 原生窗口拖拽、置顶、折叠缩窗、托盘隐藏、时间管理、明细翻页与本地图片落盘预览。
 */

(function () {
  'use strict';

  const store = window.TodoStore;
  const K = window.TodotKeys;
  const { pad2, offsetDate, defaultDueValue, shiftLocalDateTime } = window.TodoTimeUtils;

  let state = null;
  let isMaximized = false;
  let storageInfo = null;
  let hotkeyInfo = null;
  let autostartEnabled = false;
  let appVersion = '';
  // 新版：latest 是问到的最新版本号，status 是设置里那行字的状态，seen 是这次打开后已经点去看过
  const update = { latest: '', status: 'idle', askedAt: 0, seen: false };
  let detailSaveTimer = null;
  let pendingDetailPatch = null; // { id, text?, notes? }
  let recordingKey = '';
  let quickAddSessionActive = false;
  let settingsOpen = false;
  let historyOpen = false;
  let notesOpen = false;
  let tagNotes = [];
  let activeNoteTagId = '';
  let renamingTagId = null;
  let noteSaveTimer = null;
  let newPageBusy = false;
  let noteNaming = null;
  const noteCarets = new Map(); // 每页离开时光标停在哪、滚到哪
  const UNNAMED_NOTE = /^新记 \d+$/;
  let noteDirty = false;
  let lastDeletedTagId = null;
  let selectedHistoryDate = '';
  let reviewRangeDays = 7;
  let reviewAnalytics = null;
  let searchOpen = false;
  let searchQuery = '';
  let searchScope = 'all'; // 'all' | 'active' | 'done' | 'attach'
  let detailReturnTarget = 'list'; // 'list' | 'history' | 'search'
  let activeDetailId = null;
  let lastRenderedDetailId = null;
  const qaQuick = new window.TodotQuickParse.QuickParseSession();
  let qaTimePicker = null;
  let detailTimePicker = null;
  let detailWhenOpen = '';
  let qaStagedAttachments = [];
  let qaExpanded = false;
  let qaFormWidth = 314;
  let qaInputGap = 126; // 单行时，字能占的宽比整条输入框窄多少
  let qaMeasureCtx = null;
  let mainDraftSaveTimer = null;
  let draggedId = null;
  let undoTimer = null;
  let verifyModalItemId = null;
  let verifyModalDefaultToast = '';
  let verifyStagedAttachments = [];
  let verifySubmitting = false;

  const $ = (id) => document.getElementById(id);
  const el = {
    widget: $('todoWidget'),
    header: $('widgetHeader'),
    dateText: $('dateText'),
    clockText: $('clockText'),
    dayLightRail: $('dayLightRail'),
    dayLightFill: $('dayLightFill'),
    dayLightTip: $('dayLightTip'),
    btnSearch: $('btnSearch'),
    btnPin: $('btnPin'),
    btnShade: $('btnShade'),
    btnMaximize: $('btnMaximize'),
    btnTheme: $('btnTheme'),
    btnHideTray: $('btnHideTray'),
    shadeBar: $('shadeBar'),

    listView: $('listView'),
    searchBar: $('searchBar'),
    searchInput: $('searchInput'),
    btnSearchClear: $('btnSearchClear'),
    btnSearchClose: $('btnSearchClose'),
    searchScopeSeg: $('searchScopeSeg'),
    searchCount: $('searchCount'),
    searchResultsSection: $('searchResultsSection'),
    searchResultList: $('searchResultList'),
    searchEmptyTip: $('searchEmptyTip'),
    addForm: $('addForm'),
    addInput: $('addInput'),
    qaAttachBar: $('qaAttachBar'),
    qaAttachList: $('qaAttachList'),
    btnToggleQaTime: $('btnToggleQaTime'),
    qaTimeBadge: $('qaTimeBadge'),
    qaExpandBar: $('qaExpandBar'),
    btnToggleQaTimeExpanded: $('btnToggleQaTimeExpanded'),
    qaTimeBadgeExpanded: $('qaTimeBadgeExpanded'),
    qaCharCount: $('qaCharCount'),
    qaTimeBar: $('qaTimeBar'),
    qaParseBar: $('qaParseBar'),
    carryoverSection: $('carryoverSection'),
    carryoverLabel: $('carryoverLabel'),
    carryoverList: $('carryoverList'),
    todayHead: $('todayHead'),
    todayLabel: $('todayLabel'),
    activeList: $('activeList'),
    doneSection: $('doneSection'),
    btnToggleDone: $('btnToggleDone'),
    doneArrow: $('doneArrow'),
    doneLabel: $('doneLabel'),
    doneList: $('doneList'),
    emptyTip: $('emptyTip'),
    footerCount: $('footerCount'),
    btnOpenNotes: $('btnOpenNotes'),
    btnExportToday: $('btnExportToday'),
    exportMenu: $('exportMenu'),
    btnOpenHistory: $('btnOpenHistory'),
    btnOpenSettings: $('btnOpenSettings'),

    notesView: $('notesView'),
    btnNotesBack: $('btnNotesBack'),
    btnNoteExport: $('btnNoteExport'),
    btnNotePic: $('btnNotePic'),
    notePicInput: $('notePicInput'),
    picMenu: $('picMenu'),
    notesTagStrip: $('notesTagStrip'),
    notesNewTagWrap: $('notesNewTagWrap'),
    notesNewTagInput: $('notesNewTagInput'),
    btnAddNoteTag: $('btnAddNoteTag'),
    notesEditor: null, // 编辑器，bindEvents 里装上（noteeditor.js）
    notesStatusText: $('notesStatusText'),
    btnNoteToTodo: $('btnNoteToTodo'),

    historyView: $('historyView'),
    btnHistoryBack: $('btnHistoryBack'),
    historyDaysBadge: $('historyDaysBadge'),
    historyReviewCard: $('historyReviewCard'),
    reviewRangeSeg: $('reviewRangeSeg'),
    reviewSvgWrap: $('reviewSvgWrap'),
    reviewReadout: $('reviewReadout'),
    reviewKpiGrid: $('reviewKpiGrid'),
    reviewPostponeBar: $('reviewPostponeBar'),
    historyDayList: $('historyDayList'),
    historyDaySummary: $('historyDaySummary'),
    btnHistoryCopyText: $('btnHistoryCopyText'),
    btnHistoryExportText: $('btnHistoryExportText'),
    historyItemList: $('historyItemList'),

    settingsView: $('settingsView'),
    btnSettingsBack: $('btnSettingsBack'),
    setPlatformBadge: $('setPlatformBadge'),
    setDbSize: $('setDbSize'),
    setDbDirInput: $('setDbDirInput'),
    btnApplyDbDir: $('btnApplyDbDir'),
    setDbFileHint: $('setDbFileHint'),
    btnPickDbDir: $('btnPickDbDir'),
    btnOpenDbDir: $('btnOpenDbDir'),
    btnResetDbDir: $('btnResetDbDir'),
    btnBackupDbDir: $('btnBackupDbDir'),
    backupReceipt: $('backupReceipt'),
    backupReceiptText: $('backupReceiptText'),
    btnOpenLastBackup: $('btnOpenLastBackup'),
    setDbDefaultNote: $('setDbDefaultNote'),
    setKeysStatus: $('setKeysStatus'),
    keyList: $('keyList'),
    setKeysNote: $('setKeysNote'),
    btnResetKeys: $('btnResetKeys'),
    setAlertStatus: $('setAlertStatus'),
    setAlertToggle: $('setAlertToggle'),
    setAlertSoundToggle: $('setAlertSoundToggle'),
    btnPreviewAlert: $('btnPreviewAlert'),
    setVerifyStatus: $('setVerifyStatus'),
    setVerifyModeSeg: $('setVerifyModeSeg'),
    setVerifyRequiredToggle: $('setVerifyRequiredToggle'),
    setWinSizeMeta: $('setWinSizeMeta'),
    setThemeSeg: $('setThemeSeg'),
    setPinToggle: $('setPinToggle'),
    setTransToggle: $('setTransToggle'),
    setDockToggle: $('setDockToggle'),
    setDockNote: $('setDockNote'),
    setAutostartToggle: $('setAutostartToggle'),
    btnResetWinSize: $('btnResetWinSize'),
    setVersionMeta: $('setVersionMeta'),
    setUpdateText: $('setUpdateText'),
    btnCheckUpdate: $('btnCheckUpdate'),
    setUpdateToggle: $('setUpdateToggle'),
    updateStrip: $('updateStrip'),
    btnUpdateGo: $('btnUpdateGo'),
    btnUpdateSkip: $('btnUpdateSkip'),
    statDays: $('statDays'),
    statActive: $('statActive'),
    statDone: $('statDone'),
    statImages: $('statImages'),

    detailView: $('detailView'),
    detailScroll: $('detailScroll'),
    btnDetailBack: $('btnDetailBack'),
    btnDetailPrev: $('btnDetailPrev'),
    btnDetailNext: $('btnDetailNext'),
    detailIndexTag: $('detailIndexTag'),
    btnDetailDone: $('btnDetailDone'),
    btnDetailStar: $('btnDetailStar'),
    btnDetailDel: $('btnDetailDel'),
    detailTitle: $('detailTitle'),
    detailTimePickerMount: $('detailTimePickerMount'),
    detailRecurrenceSeg: $('detailRecurrenceSeg'),
    detailWhen: $('detailWhen'),
    detailWhenDate: $('detailWhenDate'),
    detailWhenTime: $('detailWhenTime'),
    detailWhenRepeat: $('detailWhenRepeat'),
    detailWhenEditHead: $('detailWhenEditHead'),
    detailWhenEditLabel: $('detailWhenEditLabel'),
    btnDetailWhenReset: $('btnDetailWhenReset'),
    btnDetailWhenDone: $('btnDetailWhenDone'),
    detailTimeGrid: $('detailTimeGrid'),
    detailCellStart: $('detailCellStart'),
    detailTagStart: $('detailTagStart'),
    detailValStart: $('detailValStart'),
    detailCellInitialDue: $('detailCellInitialDue'),
    detailTagInitialDue: $('detailTagInitialDue'),
    detailValInitialDue: $('detailValInitialDue'),
    detailCellFinalDue: $('detailCellFinalDue'),
    detailTagFinalDue: $('detailTagFinalDue'),
    detailValFinalDue: $('detailValFinalDue'),
    detailCellCompleted: $('detailCellCompleted'),
    detailTagCompleted: $('detailTagCompleted'),
    detailValCompleted: $('detailValCompleted'),
    detailWhenNote: $('detailWhenNote'),
    detailNotes: $('detailNotes'),
    detailNotesLen: $('detailNotesLen'),
    detailVerifyBlock: $('detailVerifyBlock'),
    detailVerifyNote: $('detailVerifyNote'),
    detailVerifyLen: $('detailVerifyLen'),
    detailImageDropzone: $('detailImageDropzone'),
    detailImageCount: $('detailImageCount'),
    btnPasteAttach: $('btnPasteAttach'),
    detailImageGrid: $('detailImageGrid'),
    detailFileList: $('detailFileList'),
    btnPickImage: $('btnPickImage'),
    imageFileInput: $('imageFileInput'),
    detailFooter: $('detailFooter'),
    btnDetailNextBar: $('btnDetailNextBar'),
    detailNextTitle: $('detailNextTitle'),


    verifyModal: $('verifyModal'),
    verifyBackdrop: $('verifyBackdrop'),
    verifyCard: $('verifyCard'),
    verifyReqBadge: $('verifyReqBadge'),
    btnVerifyClose: $('btnVerifyClose'),
    verifyTaskTitle: $('verifyTaskTitle'),
    verifyNoteInput: $('verifyNoteInput'),
    verifyDropzone: $('verifyDropzone'),
    btnVerifyPaste: $('btnVerifyPaste'),
    btnVerifyPickFile: $('btnVerifyPickFile'),
    verifyAttachList: $('verifyAttachList'),
    verifyDropHint: $('verifyDropHint'),
    verifyFileInput: $('verifyFileInput'),
    verifyErrorHint: $('verifyErrorHint'),
    btnVerifyCancel: $('btnVerifyCancel'),
    btnVerifyConfirm: $('btnVerifyConfirm'),

    undoBar: $('undoBar'),
    undoText: $('undoText'),
    btnUndo: $('btnUndo')
  };

  function escapeHtml(s) {
    return String(s ?? '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function updateDayLightBar() {
    const now = new Date();
    const frac = (now.getHours() * 60 + now.getMinutes() + now.getSeconds() / 60) / 1440;
    const pctStr = `${(frac * 100).toFixed(2)}%`;
    el.dayLightRail.style.setProperty('--day-pct', pctStr);
    el.dayLightRail.title = `今日已过 ${pad2(now.getHours())}:${pad2(now.getMinutes())} (${(frac * 100).toFixed(1)}%)`;
  }

  function updateClock() {
    const d = new Date();
    el.dateText.textContent = `${pad2(d.getMonth() + 1)}.${pad2(d.getDate())}`;
    el.clockText.textContent = `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
    updateDayLightBar();
    const item = activeDetailId && state.items.find((x) => x.id === activeDetailId);
    if (item) renderWhenNote(item);
  }

  function parseLocalDateTime(str) {
    if (!str || !str.includes('T')) return null;
    const [datePart, timePart] = str.split('T');
    const [y, m, d] = datePart.split('-').map(Number);
    const [hh, mm] = timePart.split(':').map(Number);
    if (!y || !m || !d) return null;
    return new Date(y, m - 1, d, hh || 0, mm || 0, 0, 0);
  }

  function sameDay(a, b) {
    return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  }

  function recurrenceLabel(rec) {
    if (rec === 'daily') return '每日';
    if (rec === 'weekdays') return '工作日';
    if (rec === 'weekly') return '每周';
    return '';
  }

  function formatCompactDateTime(str) {
    const dt = parseLocalDateTime(str);
    if (!dt) return '';
    const now = new Date();
    const tom = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
    const yes = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    const hm = `${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
    if (sameDay(dt, now)) return `今天 ${hm}`;
    if (sameDay(dt, tom)) return `明天 ${hm}`;
    if (sameDay(dt, yes)) return `昨天 ${hm}`;
    return `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())} ${hm}`;
  }

  function todayDateStr() {
    const d = new Date();
    return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
  }

  function extractDate(dtStr) {
    return dtStr && dtStr.length >= 10 ? dtStr.slice(0, 10) : '';
  }

  function daysBetweenDates(olderDateStr, newerDateStr) {
    if (!olderDateStr || !newerDateStr) return 0;
    const [y1, m1, d1] = olderDateStr.split('-').map(Number);
    const [y2, m2, d2] = newerDateStr.split('-').map(Number);
    if (!y1 || !y2) return 0;
    const a = new Date(y1, m1 - 1, d1);
    const b = new Date(y2, m2 - 1, d2);
    return Math.round((b.getTime() - a.getTime()) / 86400000);
  }

  function isCarryoverItem(item, today) {
    if (item.done) return false;
    const cDate = item.createdDate || extractDate(item.createdAt);
    const dDate = extractDate(item.dueAt);
    return Boolean((cDate && cDate < today) || (dDate && dDate < today));
  }

  function formatShortStamp(str) {
    const dt = parseLocalDateTime(str);
    if (!dt) return '';
    const now = new Date();
    const hm = `${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
    if (sameDay(dt, now)) return hm;
    return `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())} ${hm}`;
  }

  function formatDetailStamp(str) {
    const dt = parseLocalDateTime(str);
    if (!dt) return '--';
    const now = new Date();
    const md = `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())}`;
    const hm = `${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
    if (dt.getFullYear() !== now.getFullYear()) return `${dt.getFullYear()}.${md} ${hm}`;
    return `${md} ${hm}`;
  }

  function formatFullStamp(str) {
    return str ? String(str).replace('T', ' ') : '--';
  }

  function getEffectiveStartedAt(item) {
    return (item && (item.startedAt || item.createdAt)) || '';
  }

  function getEffectiveInitialDueAt(item) {
    return (item && (item.initialDueAt || item.dueAt)) || '';
  }

  function isPostponedItem(item) {
    const initDue = getEffectiveInitialDueAt(item);
    return Boolean(initDue && item && item.dueAt && item.dueAt > initDue);
  }

  function isDueAdjustedEarlier(item) {
    const initDue = getEffectiveInitialDueAt(item);
    return Boolean(initDue && item && item.dueAt && item.dueAt < initDue);
  }

  /** 超期标签：满 1 天显示「超期N天」，不足 1 天用小时/分钟 */
  function formatOverdueTag(overdueMs) {
    if (!overdueMs || overdueMs <= 0) return '';
    const totalMins = Math.max(1, Math.floor(overdueMs / 60000));
    if (totalMins >= 1440) {
      return `超期${Math.floor(totalMins / 1440)}天`;
    }
    if (totalMins >= 60) {
      const hours = Math.floor(totalMins / 60);
      const mins = totalMins % 60;
      return mins > 0 ? `超期${hours}小时${mins}分` : `超期${hours}小时`;
    }
    return `超期${totalMins}分钟`;
  }

  function getItemTimeInfo(item) {
    const now = new Date();
    const startedAt = getEffectiveStartedAt(item);
    const initialDueAt = getEffectiveInitialDueAt(item);
    const dueDt = parseLocalDateTime(item.dueAt);
    const overdueMs = dueDt && !item.done ? Math.max(0, now.getTime() - dueDt.getTime()) : 0;
    const overdue = overdueMs > 0;
    const overdueTag = overdue ? formatOverdueTag(overdueMs) : '';
    const postponed = isPostponedItem(item);
    const completedLateInitial = Boolean(
      item.done && item.completedAt && initialDueAt && item.completedAt > initialDueAt
    );
    return {
      startedShort: formatShortStamp(startedAt) || '--:--',
      createdShort: formatShortStamp(item.createdAt) || '--:--',
      initialDueShort: initialDueAt ? formatShortStamp(initialDueAt) : '',
      dueShort: item.dueAt ? formatShortStamp(item.dueAt) : '--:--',
      completedShort: item.done && item.completedAt ? formatShortStamp(item.completedAt) : '',
      startedFull: formatFullStamp(startedAt),
      initialDueFull: formatFullStamp(initialDueAt),
      dueFull: formatFullStamp(item.dueAt),
      completedFull: formatFullStamp(item.completedAt),
      postponed,
      overdue,
      overdueMs,
      overdueTag,
      completedLateInitial,
      text: item.dueAt ? formatCompactDateTime(item.dueAt) : formatCompactDateTime(startedAt)
    };
  }

  function splitTimeParts(str) {
    const dt = parseLocalDateTime(str);
    if (!dt) return { dateLabel: '未设定', hm: '--:--', overdue: false };
    const now = new Date();
    const tom = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
    const yes = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    const hm = `${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
    let dateLabel = `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())}`;
    if (sameDay(dt, now)) dateLabel = `今天 ${dateLabel}`;
    else if (sameDay(dt, tom)) dateLabel = `明天 ${dateLabel}`;
    else if (sameDay(dt, yes)) dateLabel = `昨天 ${dateLabel}`;
    return { dateLabel, hm, overdue: dt.getTime() < now.getTime() };
  }

  function isPast1730(now = new Date()) {
    return now.getHours() > 17 || (now.getHours() === 17 && now.getMinutes() >= 30);
  }

  function resolvePresetTime(key) {
    if (key === '1200') return offsetDate(0, 12, 0, 0);
    if (key === '1730') return defaultDueValue();
    return defaultDueValue();
  }

  function showUndo(msg, showUndoBtn = true) {
    if (undoTimer) clearTimeout(undoTimer);
    el.undoText.textContent = msg;
    el.btnUndo.classList.toggle('hidden', !showUndoBtn);
    el.undoBar.classList.remove('hidden');
    undoTimer = setTimeout(() => {
      el.undoBar.classList.add('hidden');
    }, 3200);
  }

  function sortItems(items) {
    return [...items].sort((a, b) => {
      if (a.important !== b.important) return a.important ? -1 : 1;
      return (a.order ?? 0) - (b.order ?? 0);
    });
  }

  function getOrderedAll() {
    const today = todayDateStr();
    const carryover = sortItems(state.items.filter((x) => isCarryoverItem(x, today)));
    const todayActive = sortItems(state.items.filter((x) => !x.done && !isCarryoverItem(x, today)));
    const done = [...state.items.filter((x) => x.done)].sort((a, b) =>
      (b.completedAt || '').localeCompare(a.completedAt || '')
    );
    return [...carryover, ...todayActive, ...done];
  }

  function autoResizeTitle() {
    el.detailTitle.style.height = 'auto';
    el.detailTitle.style.height = `${Math.max(32, el.detailTitle.scrollHeight)}px`;
  }

  function getExtLabel(name) {
    const parts = String(name || '').split('.');
    return parts.length > 1 ? parts.pop().slice(0, 5).toUpperCase() : 'FILE';
  }

  function isImageFileObj(file) {
    if (file.type && file.type.startsWith('image/')) return true;
    return /\.(png|jpe?g|webp|gif|bmp|svg)$/i.test(file.name || '');
  }

  function readFileAsDataUrl(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onerror = () => reject(new Error('读取文件失败'));
      reader.onload = () => resolve(reader.result);
      reader.readAsDataURL(file);
    });
  }

  // 读取任意浏览器 File 对象（图片保留高达 1920px，非图片文件原样读取）
  async function prepareBrowserAttachment(file) {
    const isImg = isImageFileObj(file);
    if (!isImg) {
      const dataUrl = await readFileAsDataUrl(file);
      return {
        kind: 'file',
        name: file.name || `file-${Date.now()}`,
        mime: file.type || 'application/octet-stream',
        sizeBytes: file.size || 0,
        sourcePath: null,
        dataUrl
      };
    }

    const rawUrl = await readFileAsDataUrl(file);
    if (file.type === 'image/svg+xml' || file.type === 'image/gif' || file.type === 'image/bmp') {
      return {
        kind: 'image',
        name: file.name || `截图-${Date.now()}.png`,
        mime: file.type || 'image/png',
        sizeBytes: file.size || 0,
        sourcePath: null,
        dataUrl: rawUrl
      };
    }

    return new Promise((resolve) => {
      const img = new Image();
      img.onerror = () =>
        resolve({
          kind: 'image',
          name: file.name || `截图-${Date.now()}.png`,
          mime: file.type || 'image/png',
          sizeBytes: file.size || 0,
          sourcePath: null,
          dataUrl: rawUrl
        });
      img.onload = () => {
        const maxDim = 1920;
        let { width, height } = img;
        if (width > maxDim || height > maxDim) {
          const scale = maxDim / Math.max(width, height);
          width = Math.round(width * scale);
          height = Math.round(height * scale);
        }
        const canvas = document.createElement('canvas');
        canvas.width = width;
        canvas.height = height;
        canvas.getContext('2d').drawImage(img, 0, 0, width, height);
        const mime = file.type === 'image/png' ? 'image/png' : 'image/jpeg';
        const dataUrl = canvas.toDataURL(mime, 0.88);
        resolve({
          kind: 'image',
          name: file.name || `截图-${pad2(new Date().getHours())}${pad2(new Date().getMinutes())}.${mime === 'image/png' ? 'png' : 'jpg'}`,
          mime,
          sizeBytes: file.size || 0,
          sourcePath: null,
          dataUrl
        });
      };
      img.src = rawUrl;
    });
  }

  function toBackendPayload(att) {
    return {
      kind: att.kind,
      name: att.name,
      mime: att.mime || '',
      sourcePath: att.sourcePath || null,
      dataUrl: att.sourcePath ? null : (att.dataUrl || null)
    };
  }

  function renderQaStagedAttachments() {
    const has = qaStagedAttachments.length > 0;
    el.qaAttachBar.classList.toggle('hidden', !has);
    if (!has) {
      el.qaAttachList.innerHTML = '';
      return;
    }
    el.qaAttachList.innerHTML = qaStagedAttachments
      .map((att, idx) => `
        <span class="qa-attach-chip" title="${escapeHtml(att.name)}">
          ${att.kind === 'image' && att.dataUrl
            ? `<img class="qa-attach-thumb" src="${att.dataUrl}" data-qa-pic="${idx}" title="看大图" alt="" />`
            : `<span class="qa-attach-ext">${escapeHtml(getExtLabel(att.name))}</span>`}
          <span class="qa-attach-name">${escapeHtml(att.name)}</span>
          <button type="button" class="qa-attach-rm" data-qa-rm="${idx}" title="移除">×</button>
        </span>
      `)
      .join('');
  }

  async function ingestPreparedAttachments(list, targetMode = 'auto') {
    if (!list || !list.length) return;
    if (targetMode === 'verify' || (targetMode === 'auto' && Boolean(verifyModalItemId))) {
      verifyStagedAttachments.push(...list);
      renderVerifyAttachments();
      el.verifyErrorHint.classList.add('hidden');
      showUndo(`已添加 ${list.length} 个验证凭证`, false);
      return;
    }
    const isDetailTarget = targetMode === 'detail' || (targetMode === 'auto' && Boolean(activeDetailId));

    if (isDetailTarget && activeDetailId) {
      try {
        state = await store.addAttachments(activeDetailId, list.map(toBackendPayload));
        render();
        showUndo(`已添加 ${list.length} 个附件`, false);
      } catch (err) {
        showUndo(String(err.message || err || '添加附件失败'), false);
      }
      return;
    }

    // 主页面：暂存到顶部输入框，可直接回车创建或先输入标题
    if (state.settings.shaded) {
      state = await store.updateSettings({ shaded: false });
    }
    settingsOpen = false;
    historyOpen = false;
    qaStagedAttachments.push(...list);
    render();
    el.addInput.focus();
    showUndo(`已暂存 ${list.length} 个附件，按回车即可创建待办`, false);
  }

  async function handleBrowserFiles(fileList, targetMode = 'auto') {
    const files = Array.from(fileList || []);
    if (!files.length) return;
    const prepared = [];
    for (const f of files) {
      try {
        prepared.push(await prepareBrowserAttachment(f));
      } catch (err) {
        showUndo(String(err.message || err || '读取附件失败'), false);
      }
    }
    await ingestPreparedAttachments(prepared, targetMode);
  }

  /** 剪贴板里的截图和文件：系统给得出原件就用系统的，给不出返回空，用网页拿到的 */
  async function nativeClipboardItems(webFiles) {
    if (!store.isNative()) return [];
    let items = [];
    try {
      items = (await store.readClipboardAttachments()) || [];
    } catch (_err) { /* 读不出来就当没有 */ }
    return !webFiles.length || items.some((it) => it.sourcePath || it.mime === 'image/png') ? items : [];
  }

  async function pasteFromNativeClipboard(targetMode = 'auto') {
    try {
      const items = await store.readClipboardAttachments();
      if (items && items.length > 0) {
        await ingestPreparedAttachments(items, targetMode);
        return true;
      }
    } catch (err) {
      showUndo(String(err.message || err || '读取剪贴板失败'), false);
    }
    return false;
  }

  /* ========================================================================
     渲染逻辑
     ======================================================================== */
  /** 任务进度线上的一舟一人，pct 是时间过去的百分比；到点就靠岸 */
  function ferrySvg(pct, moored) {
    return `
      <svg class="ferry ${moored ? 'is-moored' : ''}" style="--at:${pct}%" viewBox="0 0 34 20" fill="currentColor" aria-hidden="true">
        <path class="ferry-ripple" d="M-3.5 18.4q1.7-.9 3.4 0t3.4 0" fill="none" stroke="currentColor" stroke-width=".9" stroke-linecap="round"/>
        <path d="M1.2 12.6C2.6 13.6 5 14.3 9 14.5 18 14.9 27 13.9 33 11 30.6 17.2 6.6 18.6 1.2 12.6Z"/>
        <path d="M16.2 13.9C16.6 8.6 25.4 8.2 26.4 13.2Z" opacity=".62"/>
        <path d="M30 12.2V8.6" fill="none" stroke="currentColor" stroke-width=".8"/>
        <circle class="ferry-lantern" cx="30" cy="6.8" r="1.9"/>
        <g class="ferry-man">
          <path d="M6.3 14.2 7.6 6.6Q8.8 5.2 10 6.6L11.4 14.4Z"/>
          <path d="M4.2 6.3Q8.7 -.6 13.3 6.3 8.8 4.9 4.2 6.3Z"/>
        </g>
        <path class="ferry-oar" d="M11 6.4 3 19" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/>
      </svg>`;
  }

  function buildCardTimeBar(item) {
    if (!item.dueAt) return '';
    if (item.done) {
      return `<div class="card-time-rail"><div class="card-time-fill" style="--to:100%"></div></div>`;
    }
    const startDt = parseLocalDateTime(getEffectiveStartedAt(item)) || new Date();
    const endDt = parseLocalDateTime(item.dueAt);
    if (!endDt) return '';

    const nowMs = Date.now();
    const startMs = startDt.getTime();
    const endMs = endDt.getTime();
    let ratio = 1;
    if (endMs > startMs) {
      ratio = Math.max(0.03, Math.min(1, (nowMs - startMs) / (endMs - startMs)));
    } else {
      ratio = nowMs >= endMs ? 1 : 0.03;
    }

    const pct = (ratio * 100).toFixed(1);
    return `<div class="card-time-rail">
      <div class="card-time-fill" style="--to:calc(${pct}% - 9px)"></div>
      ${ferrySvg(pct, ratio >= 1)}
    </div>`;
  }

  function itemHtml(item, idx, options = {}) {
    const today = todayDateStr();
    const carry = !item.done && isCarryoverItem(item, today);
    const cDate = item.createdDate || extractDate(item.createdAt);
    const numStr = !item.done && options.showIndex !== false ? `<span class="item-index">${pad2(idx + 1)}</span>` : '';
    const ti = getItemTimeInfo(item);
    const hasNotes = Boolean(item.notes && item.notes.trim());
    const verifyText = (item.verifyNote || '').trim();
    const imgCount = Array.isArray(item.images) ? item.images.length : 0;
    const fileCount = Array.isArray(item.files) ? item.files.length : 0;
    const recurLbl = recurrenceLabel(item.recurrence);
    const titleHtml = options.highlightTerms && options.highlightTerms.length
      ? highlightText(item.text, options.highlightTerms)
      : escapeHtml(item.text);
    const snippetHtml = options.snippetHtml || '';
    const verifyPreviewHtml = options.showVerify && verifyText && !snippetHtml
      ? `<div class="item-verify-preview" title="验证结果：${escapeHtml(verifyText)}"><span class="item-verify-tag">验证</span>${escapeHtml(verifyText.replace(/\s+/g, ' '))}</div>`
      : '';
    const dateBadge = options.showDateBadge && cDate
      ? `<span class="search-date-tag" title="创建日期 ${escapeHtml(cDate)}">${escapeHtml(cDate === today ? '今天' : cDate.slice(5).replace('-', '.'))}</span>`
      : '';

    const duePartHtml = item.dueAt
      ? (ti.postponed
        ? `<span class="sub-sep">→</span><span class="sub-time is-initial-due" title="初定预计完成 ${escapeHtml(ti.initialDueFull)}">${escapeHtml(ti.initialDueShort)}</span><span class="sub-sep">→</span><span class="sub-time ${ti.overdue ? 'is-overdue' : 'is-postponed'}" title="最终预计完成（已延期） ${escapeHtml(ti.dueFull)}">${escapeHtml(ti.dueShort)}</span>`
        : `<span class="sub-sep">→</span><span class="sub-time ${ti.overdue ? 'is-overdue' : 'is-scheduled'}" title="预计完成 ${escapeHtml(ti.dueFull)}">${escapeHtml(ti.dueShort)}</span>`)
      : '';

    return `
      <li class="todo-item ${item.done ? 'is-done' : ''} ${item.important && !item.done ? 'is-important' : ''} ${carry ? 'is-carryover' : ''}" data-id="${item.id}" draggable="${!item.done && options.draggable !== false}">
        ${numStr}
        <button type="button" class="check-btn ${item.done ? 'checked' : ''}" data-act="toggle" aria-label="完成">
          <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="20 6 9 17 4 12"></polyline>
          </svg>
        </button>

        <div class="todo-main">
          <span class="todo-text">${item.done ? `<span class="ink-line">${titleHtml}</span>` : titleHtml}</span>
          ${snippetHtml}
          ${verifyPreviewHtml}
          <div class="todo-subline">
            ${dateBadge}
            ${ti.overdueTag ? `<span class="sub-carry-tag" title="已超期 ${escapeHtml(spanText(ti.overdueMs))}（截止 ${escapeHtml(ti.dueFull)}）">${escapeHtml(ti.overdueTag)}</span>` : ''}
            ${recurLbl ? `<span class="sub-recur-tag" title="周期重复：${recurLbl}（完成后自动生成下一期）">↻ ${recurLbl}</span>` : ''}
            <span class="sub-time" title="开始时间 ${escapeHtml(ti.startedFull)}">${escapeHtml(ti.startedShort)}</span>
            ${duePartHtml}
            ${ti.completedShort ? `<span class="sub-time is-completed ${ti.completedLateInitial ? 'is-late-done' : ''}" title="${ti.completedLateInitial ? '实际完成时间（超过初定预计）' : '实际完成时间（准时）'} ${escapeHtml(ti.completedFull)}">✓ ${escapeHtml(ti.completedShort)}</span>` : ''}
            ${verifyText ? `<span class="sub-verify-badge" title="验证结果：${escapeHtml(verifyText)}">已验</span>` : ''}
            ${hasNotes ? `<span class="sub-badge" title="包含明细">≡</span>` : ''}
            ${imgCount > 0 ? `<span class="sub-badge" title="包含 ${imgCount} 张图片">◫ ${imgCount}</span>` : ''}
            ${fileCount > 0 ? `<span class="sub-badge" title="包含 ${fileCount} 个文件">▤ ${fileCount}</span>` : ''}
          </div>
        </div>

        <div class="item-actions">
          ${!item.done ? `<button type="button" class="act-btn ${item.important ? 'star-on' : ''}" data-act="star" title="标为重点">${item.important ? '●' : '○'}</button>` : ''}
          <button type="button" class="act-btn del-btn" data-act="del" title="删除">×</button>
        </div>
        ${buildCardTimeBar(item)}
      </li>
    `;
  }

  function renderQaTimeIndicator() {
    const dueValue = qaQuick.dueAt;
    const parts = splitTimeParts(dueValue);
    el.btnToggleQaTime.classList.add('has-time');
    el.btnToggleQaTimeExpanded.classList.add('has-time');
    const shortBadge = parts.dateLabel.startsWith('今天')
      ? parts.hm
      : `${parts.dateLabel.replace('明天 ', '明').replace('后天 ', '后')} ${parts.hm}`;
    el.qaTimeBadge.textContent = shortBadge;
    el.qaTimeBadge.classList.remove('hidden');
    el.qaTimeBadgeExpanded.textContent = shortBadge;
    el.qaTimeBadgeExpanded.classList.remove('hidden');
    if (qaTimePicker) {
      qaTimePicker.setValue(dueValue);
    }
  }

  function renderQaParseChips() {
    const chips = qaQuick.chips;
    el.qaParseBar.classList.toggle('hidden', chips.length === 0);
    el.qaParseBar.innerHTML = chips
      .map((c) => `
        <span class="qa-parse-chip ${c.kind === 'important' ? 'is-important' : ''}" title="识别自「${escapeHtml(c.raw.trim())}」">
          ${escapeHtml(c.label)}
          <button type="button" class="qa-parse-rm" data-parse-rm="${escapeHtml(c.key)}" title="不识别，还回标题" aria-label="不识别「${escapeHtml(c.raw.trim())}」">×</button>
        </span>
      `)
      .join('');
  }

  /** 输入文字、叉掉标签或手动选时间之后，标签与时间角标一起刷新 */
  function syncQaQuick() {
    qaQuick.setText(el.addInput.value);
    renderQaParseChips();
    renderQaTimeIndicator();
  }

  function measureQaTextWidth(text) {
    if (!text) return 0;
    if (!qaMeasureCtx) {
      const c = document.createElement('canvas');
      qaMeasureCtx = c.getContext('2d');
    }
    const cs = getComputedStyle(el.addInput);
    qaMeasureCtx.font = `${cs.fontWeight || '400'} ${cs.fontSize || '13.2px'} ${cs.fontFamily || 'sans-serif'}`;
    return qaMeasureCtx.measureText(text).width;
  }

  function syncAddInputMode() {
    const val = el.addInput.value || '';
    const hasNewline = val.includes('\n');
    if (el.addForm.clientWidth) qaFormWidth = el.addForm.clientWidth;
    if (!qaExpanded && el.addInput.clientWidth > 80) {
      qaInputGap = qaFormWidth - el.addInput.clientWidth;
    }
    const compactInnerW = Math.max(140, qaFormWidth - qaInputGap);

    let nextExpanded = qaExpanded;
    if (!val) {
      nextExpanded = false;
    } else if (hasNewline) {
      nextExpanded = true;
    } else {
      const textW = measureQaTextWidth(val);
      // 刚接近单行右边界即展开，避免任何字符左移截断；收合保留滞回缓冲防止抖动
      if (!qaExpanded && textW >= compactInnerW - 10) {
        nextExpanded = true;
      } else if (qaExpanded && textW <= compactInnerW - 28) {
        nextExpanded = false;
      }
    }

    if (nextExpanded !== qaExpanded) {
      qaExpanded = nextExpanded;
      el.addForm.classList.toggle('is-expanded', qaExpanded);
      el.qaExpandBar.classList.toggle('hidden', !qaExpanded);
      el.addInput.scrollLeft = 0;
    }

    if (qaExpanded) {
      el.qaCharCount.textContent = `${val.length} 字`;
      el.addInput.style.height = 'auto';
      const targetH = Math.min(152, Math.max(62, el.addInput.scrollHeight));
      el.addInput.style.height = `${targetH}px`;
    } else {
      el.addInput.style.height = '';
    }
    syncQaQuick();
  }

  function stepDetail(delta) {
    if (!activeDetailId || !state) return;
    openWhen(''); // 先收起，正打到一半的时刻要记在这一条头上
    flushPendingDetailEdit();
    const ordered = getOrderedAll();
    if (ordered.length <= 1) return;
    const idx = ordered.findIndex((x) => x.id === activeDetailId);
    if (idx === -1) return;
    const nextIdx = (idx + delta + ordered.length) % ordered.length;
    activeDetailId = ordered[nextIdx].id;
    render();
    if (el.detailScroll) el.detailScroll.scrollTop = 0;
  }

  function hydrateDetailThumbnails(itemId, imgs) {
    imgs.forEach(async (img) => {
      try {
        const src = await store.readImage(img);
        if (activeDetailId !== itemId) return;
        const target = el.detailImageGrid.querySelector(`[data-img-el="${img.id}"]`);
        if (target) target.src = src;
      } catch (_e) {}
    });
  }

  function syncWhenEditHead(item) {
    const fullMode = detailWhenOpen === 'start' || detailWhenOpen === 'initialDue' || detailWhenOpen === 'due';
    el.detailWhenEditHead.classList.toggle('hidden', !fullMode);
    if (!fullMode || !item) return;

    if (detailWhenOpen === 'start') {
      el.detailWhenEditLabel.textContent = '调整开始时间';
      const changed = Boolean(item.startedAt && item.createdAt && item.startedAt !== item.createdAt);
      el.btnDetailWhenReset.textContent = '还原创建时间';
      el.btnDetailWhenReset.classList.toggle('hidden', !changed);
    } else if (detailWhenOpen === 'initialDue') {
      el.detailWhenEditLabel.textContent = '校准初定预计完成时间';
      el.btnDetailWhenReset.classList.add('hidden');
    } else if (detailWhenOpen === 'due') {
      el.detailWhenEditLabel.textContent = '调整最终预计完成时间';
      const initDue = getEffectiveInitialDueAt(item);
      const changed = Boolean(initDue && item.dueAt && item.dueAt !== initDue);
      el.btnDetailWhenReset.textContent = '恢复初定';
      el.btnDetailWhenReset.classList.toggle('hidden', !changed);
    }
  }

  /** 明细页的时间块：'date' / 'time' / 'repeat' / 'start' / 'initialDue' / 'due' 展开一样，'' 全收起 */
  function openWhen(name) {
    detailWhenOpen = name;
    el.detailWhen.querySelectorAll('[data-when]').forEach((btn) => {
      btn.classList.toggle('is-open', btn.dataset.when === name);
    });
    const showPicker = ['date', 'time', 'start', 'initialDue', 'due'].includes(name);
    el.detailTimePickerMount.classList.toggle('hidden', !showPicker);
    el.detailRecurrenceSeg.classList.toggle('hidden', name !== 'repeat');

    const item = activeDetailId && state ? state.items.find((x) => x.id === activeDetailId) : null;
    syncWhenEditHead(item);

    if (showPicker) {
      let targetVal = (item && item.dueAt) || defaultDueValue();
      let section = name;
      let noOverdueWarn = false;
      if (name === 'start') {
        targetVal = getEffectiveStartedAt(item) || defaultDueValue();
        section = 'full';
        noOverdueWarn = true;
      } else if (name === 'initialDue') {
        targetVal = getEffectiveInitialDueAt(item) || defaultDueValue();
        section = 'full';
        noOverdueWarn = true;
      } else if (name === 'due') {
        targetVal = (item && item.dueAt) || defaultDueValue();
        section = 'full';
        noOverdueWarn = false;
      }
      detailTimePicker?.setValue(targetVal, { resetCalendar: section === 'full' });
      detailTimePicker?.showSection(section, { noOverdueWarn });
    } else {
      detailTimePicker?.showSection('');
    }
  }

  function spanText(ms) {
    const min = Math.max(1, Math.floor(ms / 60000));
    if (min < 60) return `${min} 分钟`;
    const hours = Math.floor(min / 60);
    const remMin = min % 60;
    if (hours < 24) return remMin ? `${hours} 小时 ${remMin} 分钟` : `${hours} 小时`;
    const days = Math.floor(hours / 24);
    const remHour = hours % 24;
    return remHour ? `${days} 天 ${remHour} 小时` : `${days} 天`;
  }

  function shortDeltaText(ms) {
    const min = Math.max(1, Math.round(Math.abs(ms) / 60000));
    if (min < 60) return `${min}分`;
    const hours = Math.round(min / 60);
    if (hours < 24) return `${hours}时`;
    return `${Math.round(hours / 24)}天`;
  }

  /** 渲染明细页四个时间点（开始 / 初定预计 / 最终预计 / 实际完成） */
  function renderDetailTimeGrid(item) {
    const startedAt = getEffectiveStartedAt(item);
    const initialDueAt = getEffectiveInitialDueAt(item);
    const finalDueAt = item.dueAt || '';
    const completedAt = item.done ? (item.completedAt || '') : '';
    const postponed = isPostponedItem(item);
    const pulledEarlier = isDueAdjustedEarlier(item);

    // 1. 开始时间
    const startAdjusted = Boolean(item.startedAt && item.createdAt && item.startedAt !== item.createdAt);
    el.detailValStart.textContent = formatDetailStamp(startedAt);
    el.detailTagStart.textContent = startAdjusted ? '已调' : '可调';
    el.detailTagStart.className = `when-cell-tag ${startAdjusted ? 'is-accent' : ''}`;
    el.detailCellStart.title = startAdjusted
      ? `开始时间 ${formatFullStamp(startedAt)}（创建于 ${formatFullStamp(item.createdAt)}）· 点击调整`
      : `开始时间 ${formatFullStamp(startedAt)} · 点击手动调整`;

    // 2. 初定预计完成时间
    el.detailValInitialDue.textContent = initialDueAt ? formatDetailStamp(initialDueAt) : '未设定';
    el.detailValInitialDue.classList.toggle('is-struck', postponed);
    el.detailTagInitialDue.textContent = postponed ? '原定' : (pulledEarlier ? '原定' : '');
    el.detailTagInitialDue.className = 'when-cell-tag';
    el.detailCellInitialDue.title = `初定预计完成时间 ${formatFullStamp(initialDueAt)} · 点击可校准`;

    // 3. 最终预计完成时间
    const now = Date.now();
    const dueDt = parseLocalDateTime(finalDueAt);
    const initDueDt = parseLocalDateTime(initialDueAt);
    const isOverdue = Boolean(!item.done && dueDt && dueDt.getTime() < now);
    el.detailValFinalDue.textContent = finalDueAt ? formatDetailStamp(finalDueAt) : '未设定';
    el.detailValFinalDue.classList.toggle('is-overdue', isOverdue);
    if (postponed) {
      const diffMs = dueDt && initDueDt ? dueDt.getTime() - initDueDt.getTime() : 0;
      el.detailTagFinalDue.textContent = diffMs > 0 ? `延期 +${shortDeltaText(diffMs)}` : '已延期';
      el.detailTagFinalDue.className = 'when-cell-tag is-warn';
    } else if (pulledEarlier) {
      el.detailTagFinalDue.textContent = '已提前';
      el.detailTagFinalDue.className = 'when-cell-tag is-accent';
    } else {
      el.detailTagFinalDue.textContent = '未延期';
      el.detailTagFinalDue.className = 'when-cell-tag';
    }
    el.detailCellFinalDue.title = postponed
      ? `最终预计完成时间 ${formatFullStamp(finalDueAt)}（较初定延期）· 点击修改`
      : `最终预计完成时间 ${formatFullStamp(finalDueAt)} · 点击修改`;

    // 4. 实际完成时间（按初定预计判定准时与否）
    if (completedAt) {
      const compDt = parseLocalDateTime(completedAt);
      const lateVsInitial = Boolean(initialDueAt && completedAt > initialDueAt);
      el.detailValCompleted.textContent = formatDetailStamp(completedAt);
      el.detailValCompleted.className = `when-cell-val ${lateVsInitial ? 'is-overdue' : 'is-done'}`;
      if (lateVsInitial) {
        const diffMs = compDt && initDueDt ? compDt.getTime() - initDueDt.getTime() : 0;
        el.detailTagCompleted.textContent = diffMs > 0 ? `超初定 +${shortDeltaText(diffMs)}` : '超初定';
        el.detailTagCompleted.className = 'when-cell-tag is-warn';
        el.detailCellCompleted.title = `实际完成 ${formatFullStamp(completedAt)}（超过初定预计 ${formatFullStamp(initialDueAt)}）`;
      } else {
        el.detailTagCompleted.textContent = '准时';
        el.detailTagCompleted.className = 'when-cell-tag is-done';
        el.detailCellCompleted.title = `实际完成 ${formatFullStamp(completedAt)}（在初定预计前完成）`;
      }
    } else {
      const overdueMs = isOverdue ? Math.max(0, now - dueDt.getTime()) : 0;
      el.detailValCompleted.textContent = '未完成';
      el.detailValCompleted.className = 'when-cell-val is-empty';
      el.detailTagCompleted.textContent = isOverdue ? formatOverdueTag(overdueMs) : '';
      el.detailTagCompleted.className = `when-cell-tag ${isOverdue ? 'is-warn' : ''}`;
      el.detailCellCompleted.title = isOverdue
        ? `任务尚未完成，已超期 ${spanText(overdueMs)}`
        : '任务尚未完成';
    }
  }

  /** 一句话交代来龙去脉：几时开始、是否延期、超期或剩余时间 / 完成耗时 */
  function renderWhenNote(item) {
    const startDt = parseLocalDateTime(getEffectiveStartedAt(item));
    const initDue = parseLocalDateTime(getEffectiveInitialDueAt(item));
    const due = parseLocalDateTime(item.dueAt);
    const left = due ? due.getTime() - Date.now() : 0;
    const late = !item.done && due && left < 0;
    const parts = [`${formatShortStamp(getEffectiveStartedAt(item))} 开始`];
    if (isPostponedItem(item) && due && initDue && due.getTime() > initDue.getTime()) {
      parts.push(`较初定延期 ${spanText(due.getTime() - initDue.getTime())}`);
    }
    if (item.done) {
      const compDt = parseLocalDateTime(item.completedAt);
      if (compDt && startDt && compDt.getTime() > startDt.getTime()) {
        parts.push(`耗时 ${spanText(compDt.getTime() - startDt.getTime())}`);
      }
      parts.push(item.completedAt ? `${formatShortStamp(item.completedAt)} 做完` : '已做完');
    } else if (due) {
      parts.push(late ? `超期 ${spanText(-left)}` : `还剩 ${spanText(left)}`);
    }
    el.detailWhenNote.textContent = parts.join(' · ');
    el.detailWhenNote.classList.toggle('is-overdue', Boolean(late));
    el.detailWhenDate.classList.toggle('is-overdue', Boolean(late));
    el.detailWhenTime.classList.toggle('is-overdue', Boolean(late));
    renderDetailTimeGrid(item);
  }

  function renderDetailView() {
    const ordered = getOrderedAll();
    const idx = ordered.findIndex((x) => x.id === activeDetailId);
    const item = idx >= 0 ? ordered[idx] : null;
    if (!item) {
      activeDetailId = null;
      lastRenderedDetailId = null;
      el.detailView.classList.add('hidden');
      el.listView.classList.remove('hidden');
      return;
    }

    const total = ordered.length;
    const canSwitch = total > 1;
    el.detailIndexTag.textContent = `${pad2(idx + 1)} / ${pad2(total)}`;
    el.btnDetailPrev.disabled = !canSwitch;
    el.btnDetailNext.disabled = !canSwitch;
    el.btnDetailNextBar.disabled = !canSwitch;
    el.detailNextTitle.textContent = canSwitch ? ordered[(idx + 1) % total].text : '暂无更多条目';

    el.btnDetailDone.classList.toggle('done-on', item.done);
    el.btnDetailStar.classList.toggle('signal-on', item.important);

    const switchedItem = lastRenderedDetailId !== item.id;
    lastRenderedDetailId = item.id;

    if (switchedItem || document.activeElement !== el.detailTitle) {
      el.detailTitle.value = item.text;
    }
    autoResizeTitle();
    if (switchedItem || document.activeElement !== el.detailNotes) {
      el.detailNotes.value = item.notes || '';
    }
    el.detailNotesLen.textContent = `${(item.notes || '').length} 字`;

    const verifyNote = item.verifyNote || '';
    const showVerifyBlock = Boolean(item.done || verifyNote.trim());
    el.detailVerifyBlock.classList.toggle('hidden', !showVerifyBlock);
    if (showVerifyBlock) {
      if (switchedItem || document.activeElement !== el.detailVerifyNote) {
        el.detailVerifyNote.value = verifyNote;
      }
      el.detailVerifyLen.textContent = `${verifyNote.length} 字`;
    }

    if (switchedItem) openWhen('');
    const pickerTargetVal =
      detailWhenOpen === 'start'
        ? (getEffectiveStartedAt(item) || defaultDueValue())
        : detailWhenOpen === 'initialDue'
          ? (getEffectiveInitialDueAt(item) || defaultDueValue())
          : (item.dueAt || defaultDueValue());
    detailTimePicker?.setValue(pickerTargetVal);
    syncWhenEditHead(item);
    el.detailWhenDate.textContent = item.dueAt ? window.TodotTimePicker.readableDate(item.dueAt) : '没定日子';
    el.detailWhenTime.textContent = item.dueAt ? item.dueAt.slice(11, 16) : '--:--';
    const curRec = item.recurrence || '';
    el.detailWhenRepeat.textContent = recurrenceLabel(curRec) || '不重复';
    el.detailWhenRepeat.classList.toggle('is-empty', !curRec);
    el.detailRecurrenceSeg.querySelectorAll('[data-recur]').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.recur === curRec);
    });
    renderWhenNote(item);

    const imgs = item.images || [];
    const files = item.files || [];
    const totalAtt = imgs.length + files.length;
    el.detailImageCount.textContent = `${totalAtt} 项`;
    el.detailImageGrid.innerHTML = imgs
      .map(
        (img) => `
      <div class="img-thumb-card" data-open-img="${img.id}" title="点击查看大图">
        <img data-img-el="${img.id}" alt="${escapeHtml(img.name)}" />
        <button type="button" class="img-rm-btn" data-rm-img="${img.id}" title="移除图片">×</button>
      </div>
    `
      )
      .join('');
    hydrateDetailThumbnails(item.id, imgs);

    el.detailFileList.innerHTML = files
      .map(
        (f) => `
      <li class="file-row" data-open-file="${f.id}" title="点击用系统默认程序打开 ${escapeHtml(f.name)}">
        <span class="file-ext-tag">${escapeHtml(getExtLabel(f.name))}</span>
        <span class="file-name">${escapeHtml(f.name)}</span>
        <span class="file-size">${formatBytes(f.sizeBytes)}</span>
        <button type="button" class="file-rm-btn" data-rm-file="${f.id}" title="移除文件">×</button>
      </li>
    `
      )
      .join('');
  }

  function escapeRegExp(s) {
    return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  }

  function parseSearchTerms(q) {
    return String(q || '')
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);
  }

  function highlightText(raw, terms) {
    const safe = escapeHtml(raw);
    if (!terms || !terms.length) return safe;
    const pat = terms.map((t) => escapeRegExp(escapeHtml(t))).join('|');
    if (!pat) return safe;
    return safe.replace(new RegExp(`(${pat})`, 'gi'), '<mark class="search-hit">$1</mark>');
  }

  function buildSearchSnippet(item, terms) {
    if (!terms.length) return '';
    // 优先展示命中的附件文件名，再展示命中的明细片段
    const attNames = [
      ...(item.images || []).map((x) => x.name || ''),
      ...(item.files || []).map((x) => x.name || '')
    ].filter(Boolean);
    const matchedAtts = attNames.filter((name) => {
      const low = name.toLowerCase();
      return terms.some((t) => low.includes(t));
    });
    if (matchedAtts.length) {
      return `<div class="search-snippet"><span class="search-snippet-kind">附件</span>${highlightText(matchedAtts.slice(0, 2).join(' · '), terms)}</div>`;
    }
    const notes = String(item.notes || '').replace(/\s+/g, ' ').trim();
    if (notes) {
      const low = notes.toLowerCase();
      let firstIdx = -1;
      for (const t of terms) {
        const idx = low.indexOf(t);
        if (idx !== -1 && (firstIdx === -1 || idx < firstIdx)) firstIdx = idx;
      }
      if (firstIdx !== -1) {
        const start = Math.max(0, firstIdx - 14);
        const end = Math.min(notes.length, start + 52);
        const excerpt = `${start > 0 ? '…' : ''}${notes.slice(start, end)}${end < notes.length ? '…' : ''}`;
        return `<div class="search-snippet"><span class="search-snippet-kind">明细</span>${highlightText(excerpt, terms)}</div>`;
      }
    }
    const verify = String(item.verifyNote || '').replace(/\s+/g, ' ').trim();
    if (verify) {
      const low = verify.toLowerCase();
      let firstIdx = -1;
      for (const t of terms) {
        const idx = low.indexOf(t);
        if (idx !== -1 && (firstIdx === -1 || idx < firstIdx)) firstIdx = idx;
      }
      if (firstIdx !== -1) {
        const start = Math.max(0, firstIdx - 14);
        const end = Math.min(verify.length, start + 52);
        const excerpt = `${start > 0 ? '…' : ''}${verify.slice(start, end)}${end < verify.length ? '…' : ''}`;
        return `<div class="search-snippet"><span class="search-snippet-kind">验证</span>${highlightText(excerpt, terms)}</div>`;
      }
    }
    return '';
  }

  function computeSearchMatches() {
    if (!state || !Array.isArray(state.items)) return [];
    const terms = parseSearchTerms(searchQuery);
    const filtered = state.items.filter((item) => {
      if (searchScope === 'active' && item.done) return false;
      if (searchScope === 'done' && !item.done) return false;
      if (searchScope === 'attach') {
        const cnt = (item.images ? item.images.length : 0) + (item.files ? item.files.length : 0);
        if (cnt === 0) return false;
      }
      if (!terms.length) return true;
      const haystack = [
        item.text || '',
        item.notes || '',
        item.verifyNote || '',
        item.createdDate || '',
        item.startedAt || '',
        item.initialDueAt || '',
        item.dueAt || '',
        item.completedDate || '',
        ...(item.images || []).map((x) => x.name || ''),
        ...(item.files || []).map((x) => x.name || '')
      ]
        .join('\n')
        .toLowerCase();
      return terms.every((t) => haystack.includes(t));
    });

    // 排序：未完成优先（重点在前，按创建时间倒序），已完成按完成时间倒序
    return filtered.sort((a, b) => {
      if (a.done !== b.done) return a.done ? 1 : -1;
      if (!a.done && a.important !== b.important) return a.important ? -1 : 1;
      const keyA = a.done ? a.completedAt || a.createdAt || '' : a.createdAt || '';
      const keyB = b.done ? b.completedAt || b.createdAt || '' : b.createdAt || '';
      return keyB.localeCompare(keyA);
    });
  }

  function renderSearchPanel() {
    const terms = parseSearchTerms(searchQuery);
    el.searchBar.classList.toggle('hidden', !searchOpen);
    el.addForm.classList.toggle('hidden', searchOpen);
    el.searchResultsSection.classList.toggle('hidden', !searchOpen);
    el.btnSearch.classList.toggle('active', searchOpen);
    if (!searchOpen) return;

    if (document.activeElement !== el.searchInput && el.searchInput.value !== searchQuery) {
      el.searchInput.value = searchQuery;
    }
    el.btnSearchClear.classList.toggle('hidden', !searchQuery);
    el.searchScopeSeg.querySelectorAll('[data-scope]').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.scope === searchScope);
    });

    const matches = computeSearchMatches();
    el.searchCount.textContent = `${pad2(matches.length)} 条`;
    el.searchResultList.innerHTML = matches
      .map((it, idx) =>
        itemHtml(it, idx, {
          showIndex: false,
          draggable: false,
          showDateBadge: true,
          highlightTerms: terms,
          snippetHtml: buildSearchSnippet(it, terms)
        })
      )
      .join('');
    el.searchEmptyTip.classList.toggle('hidden', matches.length > 0);

    el.carryoverSection.classList.add('hidden');
    el.todayHead.classList.add('hidden');
    el.activeList.innerHTML = '';
    el.doneSection.classList.add('hidden');
    el.emptyTip.classList.add('hidden');
    el.footerCount.textContent = terms.length
      ? `匹配 ${pad2(matches.length)} / 共 ${pad2(state.items.length)} 条`
      : `全部留存 ${pad2(matches.length)} 条`;
  }

  function render() {
    if (!state) return;
    const s = state.settings;

    document.documentElement.setAttribute('data-theme', s.theme === 'ceramic' ? 'ceramic' : 'graphite');
    if (isMacPlatform()) document.documentElement.setAttribute('data-platform', 'mac');
    el.btnPin.classList.toggle('active', Boolean(s.alwaysOnTop));
    const searchKey = keyLabel(K.current(s).search);
    el.btnSearch.title = searchKey ? `全局搜索 (${searchKey})` : '全局搜索';
    el.btnSearch.classList.toggle('active', Boolean(searchOpen && !s.shaded && !settingsOpen && !historyOpen && !notesOpen && !activeDetailId));
    el.widget.classList.toggle('is-translucent', Boolean(s.translucent));
    el.widget.classList.toggle('is-shaded', Boolean(s.shaded));
    el.shadeBar.classList.toggle('hidden', !s.shaded);

    const today = todayDateStr();
    const carryover = sortItems(state.items.filter((x) => isCarryoverItem(x, today)));
    const todayActive = sortItems(state.items.filter((x) => !x.done && !isCarryoverItem(x, today)));
    const allActive = [...carryover, ...todayActive];
    const todayDone = [...state.items.filter((x) => x.done && (x.completedDate || extractDate(x.completedAt)) === today)].sort(
      (a, b) => (b.completedAt || '').localeCompare(a.completedAt || '')
    );

    const todayTotal = allActive.length + todayDone.length;
    const pct = todayTotal ? Math.round((todayDone.length / todayTotal) * 100) : 100;
    updateDayLightBar();

    if (s.shaded) {
      el.listView.classList.add('hidden');
      el.detailView.classList.add('hidden');
      el.settingsView.classList.add('hidden');
      el.historyView.classList.add('hidden');
      el.notesView.classList.add('hidden');
      const top = allActive[0];
      if (!top) {
        el.shadeBar.innerHTML = `<span class="shade-text" data-expand="1">今日全部完成</span><span class="shade-count" data-expand="1">展开</span>`;
      } else {
        const ti = getItemTimeInfo(top);
        el.shadeBar.innerHTML = `
          <button type="button" class="check-btn" data-shade-done="${top.id}" title="完成">
            <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2"><polyline points="20 6 9 17 4 12"/></svg>
          </button>
          <span class="shade-text" data-expand="1" title="${escapeHtml(top.text)}">${escapeHtml(top.text)}</span>
          <span class="shade-time">${escapeHtml(ti.dueShort)}</span>
          <span class="shade-count" data-expand="1">${pad2(allActive.length)}</span>
        `;
      }
      return;
    }

    if (settingsOpen) {
      el.listView.classList.add('hidden');
      el.detailView.classList.add('hidden');
      el.historyView.classList.add('hidden');
      el.notesView.classList.add('hidden');
      el.settingsView.classList.remove('hidden');
      renderSettingsView();
      return;
    }

    el.settingsView.classList.add('hidden');
    const inDetail = Boolean(activeDetailId && state.items.some((x) => x.id === activeDetailId));
    if (inDetail) {
      el.listView.classList.add('hidden');
      el.historyView.classList.add('hidden');
      el.notesView.classList.add('hidden');
      el.detailView.classList.remove('hidden');
      renderDetailView();
      return;
    }

    el.detailView.classList.add('hidden');
    if (notesOpen) {
      el.listView.classList.add('hidden');
      el.historyView.classList.add('hidden');
      el.notesView.classList.remove('hidden');
      renderNotesView();
      return;
    }

    el.notesView.classList.add('hidden');
    if (historyOpen) {
      el.listView.classList.add('hidden');
      el.historyView.classList.remove('hidden');
      renderHistoryView();
      return;
    }

    el.historyView.classList.add('hidden');
    el.listView.classList.remove('hidden');

    if (searchOpen) {
      renderSearchPanel();
      return;
    }
    el.searchBar.classList.add('hidden');
    el.addForm.classList.remove('hidden');
    el.searchResultsSection.classList.add('hidden');

    const quickAddKey = keyLabel(K.current(s).quickAdd);
    el.addInput.placeholder = quickAddKey ? `记录待办 ${quickAddKey}` : '记录待办，可贴图';

    renderQaTimeIndicator();
    renderQaStagedAttachments();

    // 1. 历史遗留未完成区块
    const hasCarry = carryover.length > 0;
    el.carryoverSection.classList.toggle('hidden', !hasCarry);
    if (hasCarry) {
      el.carryoverLabel.textContent = `遗留未完成 ${pad2(carryover.length)}`;
      el.carryoverList.innerHTML = carryover.map((it, idx) => itemHtml(it, idx)).join('');
    }

    // 2. 今日待办区块
    el.todayHead.classList.toggle('hidden', !hasCarry || todayActive.length === 0);
    el.todayLabel.textContent = `今日待办 ${pad2(todayActive.length)}`;
    el.activeList.innerHTML = todayActive.map((it, idx) => itemHtml(it, idx + carryover.length)).join('');

    // 3. 今日已完成区块（保留记录，只折叠不清除）
    const hasTodayDone = todayDone.length > 0;
    el.doneSection.classList.toggle('hidden', !hasTodayDone);
    if (hasTodayDone) {
      el.doneArrow.textContent = s.doneCollapsed ? '▸' : '▾';
      el.doneLabel.textContent = `今日已完成 ${pad2(todayDone.length)}`;
      el.doneList.classList.toggle('hidden', Boolean(s.doneCollapsed));
      el.doneList.innerHTML = todayDone.map((it, idx) => itemHtml(it, idx)).join('');
    }

    el.emptyTip.classList.toggle('hidden', allActive.length > 0 || todayDone.length > 0);
    el.footerCount.textContent =
      allActive.length > 0
        ? (hasCarry ? `遗留 ${pad2(carryover.length)} · 待办 ${pad2(allActive.length)}` : `${pad2(allActive.length)} 待办 · ${pct}%`)
        : '今日完成 · 100%';
  }

  function formatBytes(bytes) {
    if (!bytes || bytes < 1024) return `${bytes || 0} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  async function refreshStorageInfo() {
    try {
      storageInfo = await store.getStorageInfo();
    } catch (_e) {}
  }

  async function refreshHotkeyInfo() {
    try {
      hotkeyInfo = await store.getHotkeyStatus();
    } catch (_e) {}
  }

  async function refreshAutostartInfo() {
    try {
      autostartEnabled = Boolean(await store.getAutostartStatus());
    } catch (_e) {}
  }

  /** 问一次有没有新版。自己去问时连不上就当没问过，过一小时再来；人点了才说没连上 */
  async function checkUpdate(byHand = false) {
    if (update.status === 'busy') return;
    update.status = 'busy';
    renderUpdate();
    try {
      const found = await window.TodotUpdate.latest();
      if (found !== update.latest) update.seen = false;
      update.latest = found;
      update.askedAt = Date.now();
      update.status = 'same';
    } catch (_e) {
      update.status = byHand ? 'failed' : 'idle';
    }
    if (window.TodotUpdate.isNewer(update.latest, appVersion)) update.status = 'newer';
    renderUpdate();
  }

  function autoCheckUpdate() {
    if (!appVersion || state.settings.updateCheckEnabled === false) return;
    if (window.TodotUpdate.isDue(update.askedAt, Date.now())) checkUpdate();
  }

  async function openUpdatePage() {
    try {
      await store.openLink(window.TodotUpdate.pageOf(update.latest));
      update.seen = true;
      renderUpdate();
    } catch (err) {
      showUndo(String(err.message || err || '打不开 GitHub 的发布页'), false);
    }
  }

  function renderUpdate() {
    const s = state.settings;
    const { latest, status, seen } = update;
    const on = s.updateCheckEnabled !== false;
    const tell = on && !seen && window.TodotUpdate.shouldTell(latest, appVersion, s.skippedUpdate);
    el.updateStrip.classList.toggle('hidden', !tell);
    if (tell) el.btnUpdateGo.textContent = `有新版 ${latest}，去 GitHub 看看`;

    el.setVersionMeta.textContent = appVersion;
    el.setUpdateText.textContent = {
      idle: '检查新版',
      busy: '正在问 GitHub…',
      same: '已经是最新版',
      newer: `有新版 ${latest}`,
      failed: '没连上 GitHub，晚点再试',
    }[status];
    el.btnCheckUpdate.textContent = status === 'newer' ? '去下载' : '现在检查';
    el.btnCheckUpdate.classList.toggle('active', status === 'newer');
    el.btnCheckUpdate.disabled = status === 'busy' || !appVersion;
    el.setUpdateToggle.classList.toggle('active', on);
    el.setUpdateToggle.textContent = on ? '已开启' : '已关闭';
  }

  function scheduleDetailEdit(itemId, patch) {
    if (!itemId) return;
    if (pendingDetailPatch && pendingDetailPatch.id !== itemId) {
      flushPendingDetailEdit();
    }
    pendingDetailPatch = Object.assign(pendingDetailPatch || { id: itemId }, patch);
    if (detailSaveTimer) clearTimeout(detailSaveTimer);
    detailSaveTimer = setTimeout(() => {
      detailSaveTimer = null;
      flushPendingDetailEdit();
    }, 250);
  }

  async function flushPendingDetailEdit() {
    if (detailSaveTimer) {
      clearTimeout(detailSaveTimer);
      detailSaveTimer = null;
    }
    if (!pendingDetailPatch) return;
    const payload = pendingDetailPatch;
    pendingDetailPatch = null;
    const patch = {};
    if (typeof payload.text === 'string') patch.text = payload.text;
    if (typeof payload.notes === 'string') patch.notes = payload.notes;
    if (typeof payload.verifyNote === 'string') patch.verifyNote = payload.verifyNote;
    if (!Object.keys(patch).length) return;
    try {
      const next = await store.update(payload.id, patch, false);
      // 若写入途中用户又继续输入，保留新输入态不回滚内存文本
      if (next) {
        if (pendingDetailPatch && pendingDetailPatch.id === payload.id) {
          const cur = next.items.find((x) => x.id === payload.id);
          if (cur) {
            if (typeof pendingDetailPatch.text === 'string') cur.text = pendingDetailPatch.text;
            if (typeof pendingDetailPatch.notes === 'string') cur.notes = pendingDetailPatch.notes;
            if (typeof pendingDetailPatch.verifyNote === 'string') cur.verifyNote = pendingDetailPatch.verifyNote;
          }
        }
        state = next;
      }
    } catch (_e) {}
  }

  function isMacPlatform() {
    return (storageInfo && storageInfo.platform === 'macOS') || /Mac/i.test(navigator.platform || '');
  }

  function pulseQuickAddInput() {
    el.addForm.classList.remove('quick-pulse');
    void el.addForm.offsetWidth;
    el.addForm.classList.add('quick-pulse');
  }

  function cancelQuickAddSession() {
    if (!quickAddSessionActive) return;
    quickAddSessionActive = false;
    store.finishQuickAdd(false).catch(() => {});
  }

  const keyLabel = (combo) => K.label(combo, isMacPlatform());

  /** 开始录哪一个；空串是不录了 */
  function setRecording(id) {
    if (recordingKey === id) return;
    recordingKey = id;
    store.setHotkeyRecording(Boolean(id)).catch(() => {});
  }

  /** 换一个快捷键，combo 为空就是停用；换不成就留在录入态，好接着试 */
  async function applyKey(id, combo) {
    const action = K.byId(id);
    const s = state.settings;
    try {
      if (action.global) {
        const kept = id === 'summon' ? s.summonHotkey : s.quickAddHotkey;
        const res = await store.setGlobalHotkey(id, Boolean(combo), combo || kept || action.preset);
        state = res.state;
        hotkeyInfo = res.hotkeys;
      } else {
        const own = Object.assign({}, s.windowKeys);
        if (combo === action.preset) delete own[id];
        else own[id] = combo;
        state = await store.updateSettings({ windowKeys: own });
      }
      setRecording('');
      showUndo(combo ? `「${action.short}」改成 ${keyLabel(combo)} 了` : `「${action.short}」的快捷键停用了`, false);
    } catch (err) {
      showUndo(String((err && err.message) || err || '这个组合用不了'), false);
    }
    render();
  }

  async function resetKeys() {
    setRecording('');
    const keys = K.current(state.settings);
    const off = K.ACTIONS.filter((a) => a.global && keys[a.id] !== a.preset);
    try {
      // 先都放掉再换回去，两个对调过也不会互相撞
      for (const a of off) await store.setGlobalHotkey(a.id, false, a.preset);
      for (const a of off) await store.setGlobalHotkey(a.id, true, a.preset);
      showUndo('快捷键都恢复默认了', false);
    } catch (err) {
      showUndo(String((err && err.message) || err || '没能全部恢复'), false);
    }
    state = await store.updateSettings({ windowKeys: {} });
    await refreshHotkeyInfo();
    render();
  }

  /** 录入时按下的键；已经处理掉，别的地方不用再看 */
  async function recordKey(e) {
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    const id = recordingKey;
    if (e.key === 'Escape') {
      setRecording('');
      renderSettingsView();
      return;
    }
    const bare = !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
    if (bare && (e.key === 'Backspace' || e.key === 'Delete')) {
      await applyKey(id, '');
      return;
    }
    const combo = K.fromEvent(e, isMacPlatform(), K.byId(id).global);
    if (!combo) return; // 只按着修饰键，等主键
    const keys = K.current(state.settings);
    if (combo === keys[id] && !keyError(id)) {
      keepKey();
      return;
    }
    const why = K.problem(id, combo, keys, isMacPlatform());
    if (why) showUndo(why, false);
    else await applyKey(id, combo);
  }

  function keepKey() {
    setRecording('');
    renderSettingsView();
    showUndo('还是原来那个，没变', false);
  }

  const keyError = (id) => (hotkeyInfo && hotkeyInfo[id] && hotkeyInfo[id].enabled && hotkeyInfo[id].error) || '';

  function renderKeyRows() {
    const keys = K.current(state.settings);
    if (!el.keyList.childElementCount) {
      const rows = (global) =>
        K.ACTIONS.filter((a) => Boolean(a.global) === global)
          .map(
            (a) => `<div class="set-option-row">
              <span class="set-option-label">${a.title}</span>
              <button type="button" class="key-btn" data-key="${a.id}"></button>
            </div>`
          )
          .join('');
      el.keyList.innerHTML = `<p class="key-group">在哪个软件里都能按</p>${rows(true)}<p class="key-group">在 TODOT 窗口里按</p>${rows(false)}`;
    }
    let broken = '';
    for (const a of K.ACTIONS) {
      const btn = el.keyList.querySelector(`[data-key="${a.id}"]`);
      const recording = recordingKey === a.id;
      const error = keyError(a.id);
      broken = broken || error;
      btn.textContent = recording ? '按下新的组合…' : keyLabel(keys[a.id]) || '未设';
      btn.classList.toggle('is-recording', recording);
      btn.classList.toggle('is-off', !recording && !keys[a.id]);
      btn.classList.toggle('is-broken', !recording && Boolean(error));
      btn.title = error || '点一下，再按新的组合';
      btn.setAttribute('aria-label', `${a.title}：${btn.textContent}`);
    }
    el.setKeysStatus.textContent = broken ? '有的没生效' : '点一下就能改';
    el.setKeysStatus.className = `block-meta ${broken ? 'is-warn' : ''}`;
    el.btnResetKeys.disabled = !recordingKey && K.ACTIONS.every((a) => keys[a.id] === a.preset);
    el.setKeysNote.textContent = recordingKey
      ? '按下新的组合。Esc 取消，退格键停用。按了没反应，多半是被系统或别的软件占着，换一个。'
      : broken || '唤出来以后再按一次，它就收回去，键盘还给你刚才用的软件。';
  }

  function renderSettingsView() {
    const s = state.settings;
    if (storageInfo) {
      const plat = storageInfo.platform || 'Desktop';
      el.setPlatformBadge.textContent = plat === 'macOS' ? 'macOS' : plat === 'Windows' ? 'WIN' : plat;
      el.setDbSize.textContent = `SQLite · ${formatBytes(storageInfo.dbSizeBytes)}`;
      if (document.activeElement !== el.setDbDirInput) {
        el.setDbDirInput.value = storageInfo.dbDir;
      }
      el.setDbFileHint.textContent = storageInfo.dbFile;
      el.btnResetDbDir.disabled = Boolean(storageInfo.isDefault);
      el.setDbDefaultNote.textContent = `当前系统默认：${storageInfo.defaultDir}（Windows 默认 D:\\TODOT，macOS 默认 ~/Documents/TODOT）。切换目录时若目标已有数据库直接加载，否则自动迁移数据与图片。`;
    }

    renderKeyRows();

    const alertOn = s.overdueAlertEnabled !== false;
    const alertSound = s.overdueAlertSound !== false;
    el.setAlertStatus.textContent = alertOn ? '监控中' : '已关闭';
    el.setAlertStatus.className = `block-meta ${alertOn ? 'is-ok' : ''}`;
    el.setAlertToggle.classList.toggle('active', alertOn);
    el.setAlertToggle.textContent = alertOn ? '已开启' : '已关闭';
    el.setAlertSoundToggle.classList.toggle('active', alertSound);
    el.setAlertSoundToggle.textContent = alertSound ? '已开启' : '静音';
    el.setAlertSoundToggle.disabled = !alertOn;

    const verifyMode = ['all', 'important', 'off'].includes(s.verifyOnComplete) ? s.verifyOnComplete : 'all';
    const verifyReq = Boolean(s.verifyRequired);
    el.setVerifyStatus.textContent =
      verifyMode === 'off' ? '已关闭' : verifyMode === 'important' ? '仅重点任务' : '全部任务';
    el.setVerifyStatus.className = `block-meta ${verifyMode !== 'off' ? 'is-ok' : ''}`;
    el.setVerifyModeSeg.querySelectorAll('[data-verify-mode]').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.verifyMode === verifyMode);
    });
    el.setVerifyRequiredToggle.classList.toggle('active', verifyReq);
    el.setVerifyRequiredToggle.textContent = verifyReq ? '必填' : '选填';
    el.setVerifyRequiredToggle.disabled = verifyMode === 'off';

    el.setThemeSeg.querySelectorAll('[data-set-theme]').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.setTheme === s.theme);
    });
    el.setPinToggle.classList.toggle('active', Boolean(s.alwaysOnTop));
    el.setPinToggle.textContent = s.alwaysOnTop ? '已置顶' : '未置顶';
    el.setTransToggle.classList.toggle('active', Boolean(s.translucent));
    el.setTransToggle.textContent = s.translucent ? '毛玻璃' : '实底';

    const dockOn = s.edgeDockEnabled !== false;
    el.setDockToggle.classList.toggle('active', dockOn);
    el.setDockToggle.textContent = dockOn ? '已开启' : '已关闭';
    el.setDockNote.classList.toggle('hidden', !dockOn);

    el.setAutostartToggle.classList.toggle('active', Boolean(autostartEnabled));
    el.setAutostartToggle.textContent = autostartEnabled ? '已开启' : '未开启';

    renderUpdate();

    const ww = Math.round(s.windowWidth || 340);
    const wh = Math.round(s.windowHeight || 580);
    el.setWinSizeMeta.textContent = `${ww} × ${wh}`;
    el.btnResetWinSize.disabled = ww === 340 && wh === 580;

    const activeCnt = state.items.filter((x) => !x.done).length;
    const doneCnt = state.items.filter((x) => x.done).length;
    const imgCnt = state.items.reduce(
      (acc, x) => acc + (x.images ? x.images.length : 0) + (x.files ? x.files.length : 0),
      0
    );
    const daysCnt = (state.dailyLogs && state.dailyLogs.length) || (storageInfo && storageInfo.daysRecorded) || 1;
    el.statDays.textContent = pad2(daysCnt);
    el.statActive.textContent = pad2(activeCnt);
    el.statDone.textContent = pad2(doneCnt);
    el.statImages.textContent = pad2(imgCnt);
  }

  function formatDayChipLabel(dateStr) {
    const today = todayDateStr();
    const diff = daysBetweenDates(dateStr, today);
    const short = dateStr.slice(5).replace('-', '.');
    if (diff === 0) return `${short} 今天`;
    if (diff === 1) return `${short} 昨天`;
    if (diff === 2) return `${short} 前天`;
    return short;
  }

  async function refreshReviewAnalytics(days = reviewRangeDays) {
    reviewRangeDays = days === 30 ? 30 : 7;
    try {
      reviewAnalytics = await store.getReviewAnalytics(reviewRangeDays);
    } catch (_e) {
      reviewAnalytics = null;
    }
    if (historyOpen) {
      renderHistoryReviewChart();
    }
  }

  function formatReviewPointReadout(pt) {
    if (!pt) return '点击柱条定位当日记录';
    const shortD = pt.date === todayDateStr() ? '今天' : pt.date.slice(5).replace('-', '.');
    const warnParts = [];
    if (pt.overdueCount > 0) warnParts.push(`超${pt.overdueCount}`);
    if (pt.snoozedCount > 0) warnParts.push(`延${pt.snoozedCount}`);
    if (pt.dueShiftedCount > 0) warnParts.push(`改${pt.dueShiftedCount}`);
    return `${shortD} · 完${pt.completedCount} / 建${pt.createdCount}${warnParts.length ? ` · ${warnParts.join(' ')}` : ''}`;
  }

  function renderHistoryReviewChart() {
    el.reviewRangeSeg.querySelectorAll('[data-range]').forEach((btn) => {
      btn.classList.toggle('active', Number(btn.dataset.range) === reviewRangeDays);
    });

    const data = reviewAnalytics;
    if (!data || !Array.isArray(data.points) || !data.points.length) {
      el.reviewSvgWrap.innerHTML = `<div class="empty-tip" style="padding:18px 0"><p class="empty-sub">LOADING TELEMETRY...</p></div>`;
      el.reviewReadout.textContent = '--';
      el.reviewKpiGrid.innerHTML = '';
      if (el.reviewPostponeBar) el.reviewPostponeBar.textContent = '';
      return;
    }

    const pts = data.points;
    const n = pts.length;
    const is30 = n > 10;
    const W = 292;
    const padL = 16;
    const padR = 4;
    const topY = 12;
    const baseY = 66;
    const chartH = baseY - topY;
    const chartW = W - padL - padR;
    const slotW = chartW / n;
    const maxVal = Math.max(
      2,
      ...pts.map((p) => Math.max(p.createdCount || 0, p.completedCount || 0))
    );
    const today = todayDateStr();

    const gridLines = [
      `<line x1="${padL}" y1="${topY}" x2="${W - padR}" y2="${topY}" stroke="var(--border)" stroke-width="0.6" stroke-dasharray="2 2" />`,
      `<line x1="${padL}" y1="${((topY + baseY) / 2).toFixed(1)}" x2="${W - padR}" y2="${((topY + baseY) / 2).toFixed(1)}" stroke="var(--border)" stroke-width="0.6" stroke-dasharray="2 2" />`,
      `<line x1="${padL}" y1="${baseY}" x2="${W - padR}" y2="${baseY}" stroke="var(--border-strong)" stroke-width="0.8" />`,
      `<text x="${padL - 3}" y="${topY + 3}" text-anchor="end" fill="var(--text-muted)" font-family="var(--font-mono)" font-size="8">${maxVal}</text>`,
      `<text x="${padL - 3}" y="${baseY + 2}" text-anchor="end" fill="var(--text-muted)" font-family="var(--font-mono)" font-size="8">0</text>`
    ];

    const labelStep = is30 ? 7 : 1;
    const colsSvg = pts
      .map((p, idx) => {
        const x0 = padL + idx * slotW;
        const cx = x0 + slotW / 2;
        const isSel = p.date === selectedHistoryDate;
        const cH = p.createdCount > 0 ? Math.max(3, (p.createdCount / maxVal) * chartH) : 0;
        const dH = p.completedCount > 0 ? Math.max(3, (p.completedCount / maxVal) * chartH) : 0;
        const hasWarn = (p.overdueCount || 0) > 0 || (p.snoozedCount || 0) > 0;

        let bars = '';
        if (is30) {
          const bw = Math.max(3.5, slotW - 2.6);
          const bx = cx - bw / 2;
          if (cH > 0) {
            bars += `<rect x="${bx.toFixed(1)}" y="${(baseY - cH).toFixed(1)}" width="${bw.toFixed(1)}" height="${cH.toFixed(1)}" rx="1" fill="var(--accent)" fill-opacity="0.30" />`;
          }
          if (dH > 0) {
            bars += `<rect x="${bx.toFixed(1)}" y="${(baseY - dH).toFixed(1)}" width="${bw.toFixed(1)}" height="${dH.toFixed(1)}" rx="1" fill="var(--done)" fill-opacity="0.92" />`;
          }
        } else {
          const gap = 2;
          const bw = Math.min(10, Math.max(5, (slotW - 10 - gap) / 2));
          const leftX = cx - gap / 2 - bw;
          const rightX = cx + gap / 2;
          if (cH > 0) {
            bars += `<rect x="${leftX.toFixed(1)}" y="${(baseY - cH).toFixed(1)}" width="${bw.toFixed(1)}" height="${cH.toFixed(1)}" rx="1.2" fill="var(--accent)" fill-opacity="0.34" />`;
          } else {
            bars += `<rect x="${leftX.toFixed(1)}" y="${(baseY - 1.2).toFixed(1)}" width="${bw.toFixed(1)}" height="1.2" fill="var(--border)" />`;
          }
          if (dH > 0) {
            bars += `<rect x="${rightX.toFixed(1)}" y="${(baseY - dH).toFixed(1)}" width="${bw.toFixed(1)}" height="${dH.toFixed(1)}" rx="1.2" fill="var(--done)" fill-opacity="0.92" />`;
          } else {
            bars += `<rect x="${rightX.toFixed(1)}" y="${(baseY - 1.2).toFixed(1)}" width="${bw.toFixed(1)}" height="1.2" fill="var(--border)" />`;
          }
        }

        const warnDot = hasWarn
          ? `<circle cx="${cx.toFixed(1)}" cy="6.5" r="${is30 ? '1.8' : '2.2'}" fill="var(--signal)" />`
          : '';

        const selRect = isSel
          ? `<rect x="${(x0 + 0.8).toFixed(1)}" y="${topY - 2}" width="${Math.max(2, slotW - 1.6).toFixed(1)}" height="${chartH + 2}" rx="2" fill="var(--accent-soft)" /><rect x="${(x0 + 0.8).toFixed(1)}" y="${baseY}" width="${Math.max(2, slotW - 1.6).toFixed(1)}" height="1.8" fill="var(--accent)" />`
          : '';

        const showTick = !is30 || idx === 0 || idx === n - 1 || idx % labelStep === 0;
        const tickLabel = showTick
          ? `<text x="${cx.toFixed(1)}" y="79" text-anchor="middle" fill="${isSel ? 'var(--accent)' : 'var(--text-muted)'}" font-family="var(--font-mono)" font-size="8.2">${p.date === today ? '今' : p.date.slice(5).replace('-', '.')}</text>`
          : '';

        return `
          <g class="rv-col" data-rdate="${p.date}">
            <rect class="rv-hover-bg" x="${x0.toFixed(1)}" y="2" width="${slotW.toFixed(1)}" height="${baseY - 2}" fill="transparent" rx="2" />
            ${selRect}
            ${bars}
            ${warnDot}
            ${tickLabel}
          </g>
        `;
      })
      .join('');

    el.reviewSvgWrap.innerHTML = `
      <svg class="review-svg" viewBox="0 0 ${W} 84" role="img" aria-label="近 ${data.days} 天完成趋势图">
        ${gridLines.join('')}
        ${colsSvg}
      </svg>
    `;

    const selPt = pts.find((p) => p.date === selectedHistoryDate) || pts[pts.length - 1];
    el.reviewReadout.textContent = formatReviewPointReadout(selPt);

    const judged = (data.onTimeCompleted || 0) + (data.lateCompleted || 0);
    const onTimeRate = judged > 0 ? `${Math.round((data.onTimeCompleted / judged) * 100)}%` : '--';
    const pItems = data.postponedItems || 0;
    const pBase = data.postponedBase || 0;
    const postponeRate = pBase > 0 ? `${Math.round((pItems / pBase) * 100)}%` : '--';
    const postponeEvents = (data.totalSnoozed || 0) + (data.totalDueShifted || 0);
    const onTimeTip = `按初定预计完成时间判定：准时 ${data.onTimeCompleted || 0} / 超初定 ${data.lateCompleted || 0}${data.postponedCompleted ? `（含延期后完成 ${data.postponedCompleted}）` : ''}`;
    const postponeTip = `延期任务 ${pItems}/${pBase} 条（${postponeRate}）· 提醒延后 ${data.totalSnoozed || 0} 次 · 改期 ${data.totalDueShifted || 0} 次`;

    el.reviewKpiGrid.innerHTML = `
      <div class="rv-kpi" title="近 ${data.days} 天累计新建 ${data.totalCreated} / 完成 ${data.totalCompleted}">
        <span class="rv-kpi-val is-done">${pad2(data.totalCompleted || 0)}</span>
        <span class="rv-kpi-lbl">周期完成</span>
      </div>
      <div class="rv-kpi" title="${onTimeTip}">
        <span class="rv-kpi-val is-accent">${onTimeRate}</span>
        <span class="rv-kpi-lbl">初定准时</span>
      </div>
      <div class="rv-kpi" title="${postponeTip}">
        <span class="rv-kpi-val ${pItems > 0 ? 'is-signal' : ''}">${postponeRate}</span>
        <span class="rv-kpi-lbl">延期比例</span>
      </div>
      <div class="rv-kpi" title="连续每日有任务完成的天数">
        <span class="rv-kpi-val">${data.currentStreak || 0}天</span>
        <span class="rv-kpi-lbl">连续完成</span>
      </div>
    `;

    if (el.reviewPostponeBar) {
      if (pItems > 0 || postponeEvents > 0 || (data.lateCompleted || 0) > 0) {
        el.reviewPostponeBar.textContent = `延期任务 ${pItems}/${pBase} 条 · 提醒延后 ${data.totalSnoozed || 0} 次 · 改期 ${data.totalDueShifted || 0} 次 · 超初定完成 ${data.lateCompleted || 0} 条`;
        el.reviewPostponeBar.classList.add('has-warn');
      } else {
        el.reviewPostponeBar.textContent = '周期内无延期记录 · 均按初定预计推进';
        el.reviewPostponeBar.classList.remove('has-warn');
      }
    }
  }

  function renderHistoryView() {
    const logs = Array.isArray(state.dailyLogs) && state.dailyLogs.length
      ? state.dailyLogs
      : [{ date: todayDateStr(), createdCount: 0, completedCount: 0, carryoverCount: 0, pendingCount: 0 }];

    if (!selectedHistoryDate) {
      selectedHistoryDate = logs[0].date;
    }

    renderHistoryReviewChart();

    el.historyDaysBadge.textContent = `${logs.length} 天`;
    el.historyDayList.innerHTML = logs
      .map(
        (log) => `
      <button type="button" class="day-pill ${log.date === selectedHistoryDate ? 'active' : ''}" data-hdate="${log.date}">
        <span class="day-pill-date">${escapeHtml(formatDayChipLabel(log.date))}</span>
        <span class="day-pill-sub">完 ${log.completedCount} / 建 ${log.createdCount}</span>
      </button>
    `
      )
      .join('');

    const curLog = logs.find((l) => l.date === selectedHistoryDate) || {
      date: selectedHistoryDate,
      createdCount: 0,
      completedCount: 0,
      carryoverCount: 0,
      pendingCount: 0
    };
    el.historyDaySummary.innerHTML = `
      <div class="h-stat"><span class="h-stat-num">${pad2(curLog.createdCount)}</span><span class="h-stat-lbl">当日新建</span></div>
      <div class="h-stat"><span class="h-stat-num is-done">${pad2(curLog.completedCount)}</span><span class="h-stat-lbl">当日完成</span></div>
      <div class="h-stat"><span class="h-stat-num is-signal">${pad2(curLog.carryoverCount)}</span><span class="h-stat-lbl">历史遗留</span></div>
      <div class="h-stat"><span class="h-stat-num">${pad2(curLog.pendingCount)}</span><span class="h-stat-lbl">日末待办</span></div>
    `;

    // 筛选当日相关任务（当日创建 / 当日完成 / 当日存在的遗留未完成）
    const d = selectedHistoryDate;
    const dayItems = state.items
      .filter((it) => {
        const cDate = it.createdDate || extractDate(it.createdAt);
        const doneDate = it.completedDate || extractDate(it.completedAt);
        if (cDate === d || doneDate === d) return true;
        // 在 d 之前创建，且截至 d 当天仍未完成（或 d 之后才完成）
        return Boolean(cDate && cDate < d && (!it.done || (doneDate && doneDate >= d)));
      })
      .sort((a, b) => {
        if (a.done !== b.done) return a.done ? 1 : -1;
        return (a.createdAt || '').localeCompare(b.createdAt || '');
      });

    el.historyItemList.innerHTML = dayItems.length
      ? dayItems.map((it, idx) => itemHtml(it, idx, { showIndex: false, draggable: false, showVerify: true })).join('')
      : `<div class="empty-tip" style="padding:36px 12px"><p class="empty-title">当日暂无任务记录</p></div>`;
  }

  /* ========================================================================
     视图五：Tag 标签页记事本
     ======================================================================== */
  function isTypingIn(node) {
    return Boolean(node && (/^(input|textarea)$/i.test(node.tagName || '') || node.isContentEditable));
  }

  function getActiveTagNote() {
    return tagNotes.find((n) => n.id === activeNoteTagId) || tagNotes[0] || null;
  }

  function updateNotesStatus(savingState = '') {
    const text = el.notesEditor.value || '';
    const chars = text.replace(/\n/g, '').length;
    const pics = el.notesEditor.images.length;
    // 有图的时候不数行：给图腾的空行也会算进去
    const size = pics ? `${pics} 图` : `${text ? text.split('\n').length : 1} 行`;
    const cur = getActiveTagNote();
    let suffix = '';
    if (savingState === 'saving') {
      suffix = ' · 保存中...';
    } else if (cur && cur.updatedAt) {
      const hm = cur.updatedAt.split('T')[1] || '';
      if (hm) suffix = ` · 已保存 ${hm}`;
    }
    el.notesStatusText.textContent = `${chars} 字 · ${size}${suffix}`;
  }

  async function flushActiveNoteNow() {
    if (noteSaveTimer) {
      clearTimeout(noteSaveTimer);
      noteSaveTimer = null;
    }
    if (!noteDirty || !activeNoteTagId) return;
    const targetId = activeNoteTagId;
    const content = el.notesEditor.value || '';
    const { images } = el.notesEditor;
    noteDirty = false;
    try {
      const updatedAt = await store.updateTagNoteContent(targetId, content, images);
      const item = tagNotes.find((n) => n.id === targetId);
      if (item) {
        item.content = content;
        item.images = images;
        if (updatedAt) item.updatedAt = updatedAt;
      }
      if (notesOpen && activeNoteTagId === targetId) {
        updateNotesStatus();
      }
    } catch (_e) {}
  }

  function scheduleNoteSave() {
    noteDirty = true;
    const cur = getActiveTagNote();
    if (cur) {
      cur.content = el.notesEditor.value || '';
      cur.images = el.notesEditor.images;
    }
    updateNotesStatus('saving');
    if (noteSaveTimer) clearTimeout(noteSaveTimer);
    noteSaveTimer = setTimeout(() => {
      noteSaveTimer = null;
      flushActiveNoteNow();
    }, 240);
  }

  function applyTagNotesPayload(payload) {
    if (!payload) return;
    tagNotes = Array.isArray(payload.notes) ? payload.notes : [];
    activeNoteTagId = payload.activeId || (tagNotes[0] ? tagNotes[0].id : '');
  }

  async function refreshTagNotes() {
    try {
      const payload = await store.getTagNotes();
      applyTagNotesPayload(payload);
    } catch (_e) {}
  }

  function renderNotesView(focusEditor = false) {
    const cur = getActiveTagNote();
    if (cur && cur.id !== activeNoteTagId) {
      activeNoteTagId = cur.id;
    }

    el.notesTagStrip.innerHTML = tagNotes
      .map((n) => {
        const isAct = n.id === activeNoteTagId;
        if (renamingTagId === n.id) {
          return `<input type="text" class="notes-inline-input" data-rename-input="${n.id}" value="${escapeHtml(n.name)}" maxlength="24" autocomplete="off" />`;
        }
        return `
          <div class="note-tab ${isAct ? 'active' : ''}" data-note-tab="${n.id}" title="单击切换 · 双击或 F2 改名">
            ${isAct ? '<span class="note-tab-dot"></span>' : ''}
            <span class="note-tab-name">${escapeHtml(n.name)}</span>
            ${tagNotes.length > 1 ? `<button type="button" class="note-tab-del" data-del-tag="${n.id}" title="删除此标签页">×</button>` : ''}
          </div>
        `;
      })
      .join('');

    if (renamingTagId) {
      const inp = el.notesTagStrip.querySelector(`[data-rename-input="${renamingTagId}"]`);
      if (inp) {
        inp.focus();
        inp.select();
      }
    }

    const activeContent = cur ? cur.content || '' : '';
    const activeImages = (cur && cur.images) || [];
    if (el.notesEditor.page !== activeNoteTagId || (!el.notesEditor.focused && !el.notesEditor.holds(activeContent, activeImages))) {
      el.notesEditor.open(activeNoteTagId, activeContent, activeImages, noteCarets.get(activeNoteTagId));
    }
    const keys = K.current(state.settings);
    const withKey = (text, combo) => (combo ? `${text} (${keyLabel(combo)})` : text);
    el.btnNoteToTodo.title = withKey('把选中的字（或光标所在行）转成一条待办', keys.noteToTodo);
    el.notesEditor.placeholder = [
      '直接写，自动保存',
      '',
      '写法照 Markdown，写完就变样：',
      '# 标题　**重点**　==标亮==',
      '- 列表　1. 编号　- [ ] 打勾',
      '> 引用　[字](网址)　``` 代码',
      '图片直接粘贴、拖进来，想放哪儿放哪儿',
      '',
      keys.newNote ? `${keyLabel(keys.newNote)} 新的一页，名字取自第一行` : '新的一页，名字取自第一行'
    ].join('\n');

    updateNotesStatus();

    const activeTabEl = el.notesTagStrip.querySelector('.note-tab.active');
    if (activeTabEl) {
      activeTabEl.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    if (focusEditor && !renamingTagId) {
      requestAnimationFrame(() => el.notesEditor.focus());
    }
  }

  // ---- 记事本里的图 ----

  function viewNotePic(pic) {
    const { fileName, name, mime } = pic;
    store.viewImage({ kind: 'note-image', fileName, name, mime }, () => {
      el.notesEditor.dropPic(pic.id);
      showUndo(`图删掉了，按 ${keyLabel('Mod+Z')} 找回来`, false);
    }).catch(() => showUndo('打不开看图窗口', false));
  }

  async function decodePic(src) {
    const img = new Image();
    img.src = src;
    await img.decode();
    return img;
  }

  /** 画成 PNG：剪贴板只认它，截图里的 BMP 也换成它再存 */
  async function onCanvas(src) {
    const img = await decodePic(src);
    const canvas = document.createElement('canvas');
    canvas.width = img.naturalWidth || 300;
    canvas.height = img.naturalHeight || 300;
    canvas.getContext('2d').drawImage(img, 0, 0, canvas.width, canvas.height);
    return canvas;
  }

  /** 收进来几个文件：存好，量好大小，摆到页上。native 为真时先问系统要原件 */
  async function addNotePics(files, point, native) {
    const page = activeNoteTagId;
    let found = native ? await nativeClipboardItems(files) : [];
    if (!found.length) {
      found = await Promise.all(files.map(async (f) => ({
        kind: isImageFileObj(f) ? 'image' : 'file',
        name: f.name,
        mime: f.type,
        dataUrl: isImageFileObj(f) ? await readFileAsDataUrl(f) : null
      })));
    }
    const images = found.filter((f) => f.kind === 'image');
    const added = [];
    for (const image of images) {
      try {
        const item = { ...image };
        if (item.mime === 'image/bmp' && item.dataUrl) {
          item.dataUrl = (await onCanvas(item.dataUrl)).toDataURL('image/png');
          item.mime = 'image/png';
          item.name = item.name.replace(/\.bmp$/i, '.png');
        }
        const pic = await store.addNoteImage(page, toBackendPayload(item));
        const img = await decodePic(await store.readImage({ ...pic, kind: 'note-image' }));
        added.push({ ...pic, picW: img.naturalWidth || 300, picH: img.naturalHeight || 300 });
      } catch (_err) { /* 打不开的，下面一起说 */ }
    }
    if (page !== activeNoteTagId || !notesOpen) {
      if (added.length) showUndo('刚才换了页，图没放进去，再来一次', false);
      return;
    }
    if (added.length) el.notesEditor.addPics(added, point);
    if (added.length < images.length) showUndo('有图打不开，没放进来', false);
    else if (images.length < found.length) showUndo('记事本里只能放图片', false);
  }

  /** 单独一张图放的是图本身，不然是 Markdown 文字 */
  async function copyFromNote({ pic, text }) {
    try {
      const item = pic
        ? { 'image/png': store.readImage({ ...pic, kind: 'note-image' }).then(onCanvas).then((c) => new Promise((ok) => { c.toBlob(ok, 'image/png'); })) }
        : { 'text/plain': Promise.resolve(new Blob([text], { type: 'text/plain' })) };
      await navigator.clipboard.write([new ClipboardItem(item)]);
      showUndo(pic ? '图片已复制' : '已复制', false);
      return true;
    } catch (_err) {
      showUndo('没能放进剪贴板', false);
      return false;
    }
  }

  async function openNotes() {
    await flushPendingDetailEdit();
    cancelQuickAddSession();
    setRecording('');
    notesOpen = true;
    historyOpen = false;
    settingsOpen = false;
    searchOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    renamingTagId = null;
    await refreshTagNotes();
    render();
    requestAnimationFrame(() => el.notesEditor.focus());
  }

  /** 离开这一页之前：存好、记住光标，没起名的按第一行取名 */
  async function leaveNotePage() {
    if (el.notesEditor.page === activeNoteTagId) noteCarets.set(activeNoteTagId, el.notesEditor.place());
    await flushActiveNoteNow();
    await nameNoteByFirstLine();
  }

  /** 点别的标签时，失焦和换页会各叫一次，合成一回 */
  function nameNoteByFirstLine() {
    if (!noteNaming) {
      noteNaming = giveNoteItsName().finally(() => {
        noteNaming = null;
      });
    }
    return noteNaming;
  }

  async function giveNoteItsName() {
    const cur = getActiveTagNote();
    if (!cur || renamingTagId || !UNNAMED_NOTE.test(cur.name)) return;
    const name = window.TodotNoteText.nameFrom(window.TodotNoteMark.clean(cur.content || ''));
    if (!name) return;
    try {
      await store.renameTagNote(cur.id, name);
      // 只换名字，不拿返回的整包覆盖：等它回来的工夫可能又打了几个字
      const item = tagNotes.find((n) => n.id === cur.id);
      if (item) item.name = name;
      // 只改这几个字，不重画标签栏：失焦往往正是因为在点别的标签，重画会把那一下点丢
      const label = el.notesTagStrip.querySelector(`[data-note-tab="${cur.id}"] .note-tab-name`);
      if (label) label.textContent = name;
    } catch (_e) {}
  }

  /** 快捷键：直接开一页空的，不先问名字；手上这页本来就空着就用它 */
  async function newNotePage() {
    if (newPageBusy) return;
    newPageBusy = true;
    try {
      if (!notesOpen) await openNotes();
      await leaveNotePage();
      const cur = getActiveTagNote();
      if (!cur || !UNNAMED_NOTE.test(cur.name) || (cur.content || '').trim() || (cur.images || []).length) {
        const taken = new Set(tagNotes.map((n) => n.name));
        let n = 1;
        while (taken.has(`新记 ${n}`)) n += 1;
        applyTagNotesPayload(await store.createTagNote(`新记 ${n}`));
        lastDeletedTagId = null;
      }
      renamingTagId = null;
      renderNotesView(true);
    } catch (err) {
      showUndo(String(err.message || err || '没能新建一页'), false);
    } finally {
      newPageBusy = false;
    }
  }

  async function closeNotes() {
    await leaveNotePage();
    renamingTagId = null;
    el.notesNewTagWrap.classList.add('hidden');
    notesOpen = false;
    render();
  }

  async function switchNoteTab(nextId) {
    if (!nextId || nextId === activeNoteTagId) return;
    await leaveNotePage();
    renamingTagId = null;
    activeNoteTagId = nextId;
    store.setActiveTagNote(nextId).catch(() => {});
    renderNotesView(true);
  }

  async function openHistory() {
    await flushPendingDetailEdit();
    await flushActiveNoteNow();
    cancelQuickAddSession();
    setRecording('');
    historyOpen = true;
    notesOpen = false;
    settingsOpen = false;
    searchOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    render();
    await refreshReviewAnalytics(reviewRangeDays);
  }

  function closeHistory() {
    historyOpen = false;
    render();
  }

  async function openSettings() {
    await flushPendingDetailEdit();
    flushActiveNoteNow();
    cancelQuickAddSession();
    setRecording('');
    settingsOpen = true;
    historyOpen = false;
    notesOpen = false;
    searchOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    await Promise.all([refreshStorageInfo(), refreshHotkeyInfo(), refreshAutostartInfo()]);
    render();
  }

  function closeSettings() {
    setRecording('');
    settingsOpen = false;
    render();
  }

  async function applyNewDbDir(rawDir) {
    try {
      const res = await store.setDataDir(rawDir);
      state = res.state;
      storageInfo = res.storage;
      await Promise.all([refreshHotkeyInfo(), refreshTagNotes()]);
      render();
      if (res.mode === 'loaded') showUndo('已加载目标目录的本地数据库', false);
      else if (res.mode === 'migrated') showUndo('已将数据与图片迁移至新目录', false);
      else showUndo('当前已在该目录', false);
    } catch (err) {
      showUndo(String(err.message || err || '切换目录失败'), false);
    }
  }
  async function openSearch() {
    await flushPendingDetailEdit();
    await flushActiveNoteNow();
    cancelQuickAddSession();
    setRecording('');
    if (state && state.settings && state.settings.shaded) {
      state = await store.updateSettings({ shaded: false });
    }
    settingsOpen = false;
    historyOpen = false;
    notesOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    searchOpen = true;
    render();
    requestAnimationFrame(() => {
      el.searchInput.focus();
      el.searchInput.select();
    });
  }

  function closeSearch() {
    if (!searchOpen) return;
    searchOpen = false;
    searchQuery = '';
    searchScope = 'all';
    el.searchInput.value = '';
    render();
  }

  function openDetail(id, fromView = 'list') {
    cancelQuickAddSession();
    detailReturnTarget = fromView;
    settingsOpen = false;
    activeDetailId = id;
    render();
  }

  function closeDetail() {
    openWhen('');
    flushPendingDetailEdit();
    activeDetailId = null;
    lastRenderedDetailId = null;
    historyOpen = detailReturnTarget === 'history';
    searchOpen = detailReturnTarget === 'search';
    render();
    if (historyOpen) {
      refreshReviewAnalytics(reviewRangeDays);
    } else if (searchOpen) {
      requestAnimationFrame(() => el.searchInput.focus());
    }
  }

  /** 点明细里的图：去看大图的窗口 */
  function viewItemImage(imageId) {
    const itemId = activeDetailId;
    const img = state.items.find((x) => x.id === itemId)?.images?.find((i) => i.id === imageId);
    if (!img) return;
    store.viewImage(img, async () => {
      state = await store.removeImage(itemId, imageId);
      render();
      showUndo('已删除图片');
    }).catch(() => showUndo('打不开看图窗口', false));
  }

  /* ========================================================================
     事件绑定
     ======================================================================== */
  function bindEvents() {
    // 顶部栏原生拖拽窗口；全屏放大时按住拖动 >= 5px 自动还原到缩小尺寸并无缝继续拖动；双击切换铺满/还原
    el.header.addEventListener('mousedown', (e) => {
      if (e.button !== 0 || e.target.closest('button') || e.detail >= 2) return;
      if (!isMaximized) {
        store.startDrag().catch(() => {});
        return;
      }
      const startX = e.screenX;
      const startY = e.screenY;
      const grabRatio = Math.min(0.92, Math.max(0.08, e.clientX / Math.max(window.innerWidth, 1)));
      const grabOffsetY = Math.min(48, Math.max(8, e.clientY));
      const cleanup = () => {
        window.removeEventListener('mousemove', onMove, true);
        window.removeEventListener('mouseup', cleanup, true);
        window.removeEventListener('blur', cleanup);
      };
      const onMove = (mv) => {
        if ((mv.buttons & 1) === 0) {
          cleanup();
          return;
        }
        if (Math.hypot(mv.screenX - startX, mv.screenY - startY) >= 5) {
          cleanup();
          store.dragFromMaximized(grabRatio, grabOffsetY).catch(() => {});
        }
      };
      window.addEventListener('mousemove', onMove, true);
      window.addEventListener('mouseup', cleanup, true);
      window.addEventListener('blur', cleanup);
    });

    el.header.addEventListener('dblclick', (e) => {
      if (e.target.closest('button')) return;
      store.toggleMaximize().catch(() => {});
    });

    // 四角原生拖动放大/缩小窗口
    document.querySelectorAll('[data-resize]').forEach((corner) => {
      corner.addEventListener('mousedown', (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.stopPropagation();
        store.startResize(corner.dataset.resize).catch(() => {});
      });
    });

    // 同步编辑焦点与悬停态给边缘吸附引擎（输入期间不自动收起）
    document.addEventListener('focusin', (e) => {
      if (isTypingIn(e.target)) store.setDockEditing(true).catch(() => {});
    });
    document.addEventListener('focusout', () => {
      setTimeout(() => store.setDockEditing(Boolean(verifyModalItemId) || isTypingIn(document.activeElement)).catch(() => {}), 30);
    });
    document.documentElement.addEventListener('mouseenter', () => {
      store.setDockHover(true).catch(() => {});
    });
    document.documentElement.addEventListener('mouseleave', () => {
      store.setDockHover(false).catch(() => {});
    });

    el.btnSearch.addEventListener('click', () => {
      if (searchOpen && !settingsOpen && !historyOpen && !notesOpen && !activeDetailId) {
        closeSearch();
      } else {
        openSearch();
      }
    });

    el.searchInput.addEventListener('input', () => {
      searchQuery = el.searchInput.value;
      renderSearchPanel();
    });

    el.searchInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
        const firstLi = el.searchResultList.querySelector('.todo-item');
        if (firstLi) {
          e.preventDefault();
          openDetail(firstLi.dataset.id, 'search');
        }
      }
    });

    el.btnSearchClear.addEventListener('click', () => {
      searchQuery = '';
      el.searchInput.value = '';
      renderSearchPanel();
      el.searchInput.focus();
    });

    el.btnSearchClose.addEventListener('click', closeSearch);

    el.searchScopeSeg.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-scope]');
      if (!btn) return;
      searchScope = btn.dataset.scope || 'all';
      renderSearchPanel();
      el.searchInput.focus();
    });

    el.btnPin.addEventListener('click', async () => {
      state = await store.updateSettings({ alwaysOnTop: !state.settings.alwaysOnTop });
      render();
    });

    el.btnShade.addEventListener('click', async () => {
      state = await store.updateSettings({ shaded: !state.settings.shaded });
      render();
    });

    el.btnMaximize.addEventListener('click', () => {
      store.toggleMaximize().catch(() => {});
    });

    el.btnTheme.addEventListener('click', async () => {
      const next = state.settings.theme === 'ceramic' ? 'graphite' : 'ceramic';
      state = await store.updateSettings({ theme: next });
      render();
    });

    el.btnHideTray.addEventListener('click', () => {
      store.hideToTray().catch(() => {});
    });

    // ---- 导出：到剪贴板，或存成文件 ----

    /** text 可以是还没到手的 Promise：WebKit 只认点下去那一刻发起的复制，等拿到字再写就被拦了 */
    async function exportToClipboard(text) {
      try {
        const blob = Promise.resolve(text).then((t) => new Blob([t], { type: 'text/plain' }));
        await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })]);
        showUndo('已导出到剪贴板，直接粘贴就行', false);
      } catch (_err) {
        showUndo('没能放进剪贴板', false);
      }
    }

    /** save() 会弹系统的存储窗口，返回存好的路径；点了取消就是空的 */
    async function exportToFile(save) {
      try {
        const path = await save();
        if (path) showUndo(`已导出至 ${path.split(/[/\\]/).pop() || path}`, false);
      } catch (err) {
        showUndo(String(err.message || err || '导出失败'), false);
      }
    }

    const copyDay = (date) => exportToClipboard(store.getDailyExportText(date));
    const saveDay = (date) => exportToFile(() => store.exportDailyText(date));

    // 小菜单：导出、图片右键共用。开着时是 { menu, anchor, back, 各项做什么 }
    let picking = null;
    const closeMenu = () => {
      if (picking) picking.menu.classList.add('hidden');
      picking = null;
    };
    /** at 是贴着谁弹（按钮的框，或者鼠标点的那一下）；actions 的名字对着按钮上的 data-pick */
    function openMenu(menu, at, back, actions, anchor = null) {
      closeMenu();
      picking = { menu, anchor, back, actions };
      menu.classList.remove('hidden');
      const box = menu.offsetParent.getBoundingClientRect();
      const up = at.top - box.top > box.height / 2; // 在下半截就往上弹
      menu.style.top = `${up ? at.top - box.top - menu.offsetHeight - 6 : at.bottom - box.top + 6}px`;
      menu.style.left = `${Math.max(8, Math.min(at.right - box.left, box.width - 8) - menu.offsetWidth)}px`;
      menu.querySelector('button').focus({ preventScroll: true });
    }
    function toggleExportMenu(anchor, actions) {
      if (picking && picking.anchor === anchor) closeMenu();
      else openMenu(el.exportMenu, anchor.getBoundingClientRect(), anchor, actions, anchor);
    }

    for (const menu of [el.exportMenu, el.picMenu]) {
      menu.addEventListener('click', (e) => {
        const btn = e.target.closest('[data-pick]');
        if (!btn || !picking) return;
        const run = picking.actions[btn.dataset.pick];
        closeMenu();
        run();
      });
      menu.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') {
          const { back } = picking;
          closeMenu();
          back.focus();
        } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          const all = [...menu.children];
          const to = all.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : -1);
          all[(to + all.length) % all.length].focus();
        } else return;
        e.preventDefault();
        e.stopPropagation(); // 只收菜单，别连整页一起关了
      });
    }
    document.addEventListener('mousedown', (e) => {
      if (picking && !picking.menu.contains(e.target) && !(picking.anchor && picking.anchor.contains(e.target))) closeMenu();
    }, true);
    window.addEventListener('blur', closeMenu);

    el.btnOpenNotes.addEventListener('click', openNotes);
    el.btnNotesBack.addEventListener('click', closeNotes);

    // Tag 标签页条交互：切换、双击改名、删除、滚轮横滑
    el.notesTagStrip.addEventListener(
      'wheel',
      (e) => {
        if (Math.abs(e.deltaY) > 0) {
          e.preventDefault();
          el.notesTagStrip.scrollLeft += e.deltaY;
        }
      },
      { passive: false }
    );

    el.notesTagStrip.addEventListener('click', async (e) => {
      const delBtn = e.target.closest('[data-del-tag]');
      if (delBtn) {
        e.stopPropagation();
        const delId = delBtn.dataset.delTag;
        const targetNote = tagNotes.find((n) => n.id === delId);
        await flushActiveNoteNow();
        try {
          const payload = await store.deleteTagNote(delId);
          applyTagNotesPayload(payload);
          lastDeletedTagId = delId;
          renderNotesView(true);
          showUndo(`已移除标签「${targetNote ? targetNote.name : ''}」`);
        } catch (err) {
          showUndo(String(err.message || err || '删除标签失败'), false);
        }
        return;
      }
      const tab = e.target.closest('[data-note-tab]');
      if (tab) {
        await switchNoteTab(tab.dataset.noteTab);
      }
    });

    el.notesTagStrip.addEventListener('dblclick', (e) => {
      const tab = e.target.closest('[data-note-tab]');
      if (!tab || e.target.closest('[data-del-tag]')) return;
      renamingTagId = tab.dataset.noteTab;
      renderNotesView(false);
    });

    const commitTagRename = async (inp) => {
      if (!inp || !renamingTagId) return;
      const targetId = renamingTagId;
      const nextName = inp.value.trim();
      renamingTagId = null;
      if (!nextName) {
        renderNotesView(true);
        return;
      }
      try {
        const payload = await store.renameTagNote(targetId, nextName);
        applyTagNotesPayload(payload);
      } catch (err) {
        showUndo(String(err.message || err || '重命名失败'), false);
      }
      renderNotesView(true);
    };

    el.notesTagStrip.addEventListener('keydown', (e) => {
      const inp = e.target.closest('[data-rename-input]');
      if (!inp) return;
      if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
        e.preventDefault();
        commitTagRename(inp);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation(); // 只放弃改名，别连整页一起关了
        renamingTagId = null;
        renderNotesView(true);
      }
    });

    el.notesTagStrip.addEventListener('focusout', (e) => {
      const inp = e.target.closest('[data-rename-input]');
      if (inp && renamingTagId) {
        commitTagRename(inp);
      }
    });

    const openNewTagInput = () => {
      el.notesNewTagWrap.classList.remove('hidden');
      el.notesNewTagInput.value = '';
      el.notesNewTagInput.focus();
    };

    const commitNewTag = async () => {
      if (el.notesNewTagWrap.classList.contains('hidden')) return;
      const name = el.notesNewTagInput.value.trim();
      el.notesNewTagWrap.classList.add('hidden');
      el.notesNewTagInput.value = '';
      if (!name) {
        el.notesEditor.focus();
        return;
      }
      await flushActiveNoteNow();
      try {
        const payload = await store.createTagNote(name);
        applyTagNotesPayload(payload);
        lastDeletedTagId = null;
        renderNotesView(true);
      } catch (err) {
        showUndo(String(err.message || err || '创建标签失败'), false);
      }
    };

    el.btnAddNoteTag.addEventListener('click', () => {
      if (el.notesNewTagWrap.classList.contains('hidden')) {
        openNewTagInput();
      } else {
        commitNewTag();
      }
    });

    el.notesNewTagInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
        e.preventDefault();
        commitNewTag();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        el.notesNewTagWrap.classList.add('hidden');
        el.notesNewTagInput.value = '';
        el.notesEditor.focus();
      }
    });

    el.notesNewTagInput.addEventListener('blur', () => {
      setTimeout(() => {
        if (!el.notesNewTagWrap.classList.contains('hidden') && document.activeElement !== el.btnAddNoteTag) {
          commitNewTag();
        }
      }, 60);
    });

    // 记事本正文区：边写边渲染、边写边存
    el.notesEditor = window.TodotNoteEditor.create($('notesEditor'), {
      onInput: scheduleNoteSave,
      onBlur: async () => {
        await flushActiveNoteNow();
        await nameNoteByFirstLine();
      },
      onOpen: async (url) => {
        try {
          await store.openLink(url);
        } catch (err) {
          showUndo(String(err.message || err || '打不开这个链接'), false);
        }
      },
      pics: {
        load: (pic) => store.readImage({ ...pic, kind: 'note-image' }),
        onView: viewNotePic,
        onMenu: (pic, { x, y }) => openMenu(el.picMenu, { top: y, bottom: y, right: x + 96 }, el.notesEditor, {
          view: () => viewNotePic(pic),
          copy: () => el.notesEditor.copy(false),
          cut: () => el.notesEditor.copy(true),
          drop: () => {
            el.notesEditor.erase();
            el.notesEditor.focus();
          }
        }),
        onFiles: addNotePics,
        adopt: (fileName) => store.adoptNoteImage(activeNoteTagId, fileName),
        copy: copyFromNote
      }
    });
    el.btnNotePic.addEventListener('click', () => el.notePicInput.click());
    el.notePicInput.addEventListener('change', async () => {
      const files = [...el.notePicInput.files];
      el.notePicInput.value = '';
      await addNotePics(files, null, false);
      el.notesEditor.focus();
    });

    el.btnNoteExport.addEventListener('click', () => toggleExportMenu(el.btnNoteExport, {
      copy: () => {
        const text = el.notesEditor.markdown;
        if (text.trim()) exportToClipboard(text);
        else showUndo('这一页还没有内容', false);
      },
      save: () => exportToFile(async () => {
        await flushActiveNoteNow();
        return store.exportTagNoteText(activeNoteTagId, el.notesEditor.markdown);
      })
    }));

    el.btnNoteToTodo.addEventListener('click', async () => {
      await flushActiveNoteNow();
      const full = el.notesEditor.value || '';
      const start = el.notesEditor.selectionStart || 0;
      const end = el.notesEditor.selectionEnd || 0;
      let snippet = '';
      if (end > start) {
        snippet = full.slice(start, end).trim();
      } else {
        // 未选中时提取光标所在行
        const before = full.lastIndexOf('\n', Math.max(0, start - 1));
        const after = full.indexOf('\n', start);
        snippet = full.slice(before + 1, after === -1 ? full.length : after).trim();
      }
      if (!snippet) {
        showUndo('请先选中文字或把光标放在有内容的行上', false);
        return;
      }
      const lines = snippet.replace(/\r\n/g, '\n').split('\n');
      const title = window.TodotNoteMark.clean(lines[0] || '', true).trim();
      const notes = lines.slice(1).join('\n').trim();
      try {
        state = await store.add({
          text: title,
          notes,
          dueAt: defaultDueValue(),
          attachments: []
        });
        showUndo(`已转为待办：${title.slice(0, 18)}${title.length > 18 ? '…' : ''}`, false);
      } catch (err) {
        showUndo(String(err.message || err || '转待办失败'), false);
      }
    });

    el.btnExportToday.addEventListener('click', () => toggleExportMenu(el.btnExportToday, {
      copy: () => copyDay(todayDateStr()),
      save: () => saveDay(todayDateStr())
    }));
    el.btnHistoryExportText.addEventListener('click', () => saveDay(selectedHistoryDate || todayDateStr()));
    el.btnHistoryCopyText.addEventListener('click', () => copyDay(selectedHistoryDate || todayDateStr()));

    el.btnOpenHistory.addEventListener('click', openHistory);
    el.btnHistoryBack.addEventListener('click', closeHistory);
    el.reviewRangeSeg.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-range]');
      if (!btn) return;
      const days = Number(btn.dataset.range) || 7;
      if (days !== reviewRangeDays || !reviewAnalytics) {
        refreshReviewAnalytics(days);
      }
    });
    el.reviewSvgWrap.addEventListener('click', (e) => {
      const col = e.target.closest('[data-rdate]');
      if (!col) return;
      selectedHistoryDate = col.dataset.rdate;
      renderHistoryView();
    });
    el.reviewSvgWrap.addEventListener('mousemove', (e) => {
      const col = e.target.closest('[data-rdate]');
      if (!col || !reviewAnalytics) return;
      const pt = reviewAnalytics.points.find((p) => p.date === col.dataset.rdate);
      if (pt) el.reviewReadout.textContent = formatReviewPointReadout(pt);
    });
    el.reviewSvgWrap.addEventListener('mouseleave', () => {
      if (!reviewAnalytics) return;
      const pt =
        reviewAnalytics.points.find((p) => p.date === selectedHistoryDate) ||
        reviewAnalytics.points[reviewAnalytics.points.length - 1];
      el.reviewReadout.textContent = formatReviewPointReadout(pt);
    });
    el.historyDayList.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-hdate]');
      if (!btn) return;
      selectedHistoryDate = btn.dataset.hdate;
      renderHistoryView();
    });

    el.btnOpenSettings.addEventListener('click', openSettings);
    el.btnSettingsBack.addEventListener('click', closeSettings);

    el.btnApplyDbDir.addEventListener('click', () => {
      const val = el.setDbDirInput.value.trim();
      if (val) applyNewDbDir(val);
    });

    el.setDbDirInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        const val = el.setDbDirInput.value.trim();
        if (val) applyNewDbDir(val);
      }
    });

    el.btnPickDbDir.addEventListener('click', async () => {
      try {
        const picked = await store.pickDataDir();
        if (picked) {
          el.setDbDirInput.value = picked;
          await applyNewDbDir(picked);
        }
      } catch (err) {
        showUndo(String(err.message || err || '打开目录选择框失败'), false);
      }
    });

    el.btnOpenDbDir.addEventListener('click', async () => {
      try {
        await store.openDataDir();
      } catch (err) {
        showUndo(String(err.message || err || '打开目录失败'), false);
      }
    });

    el.btnResetDbDir.addEventListener('click', async () => {
      try {
        const res = await store.resetDataDir();
        state = res.state;
        storageInfo = res.storage;
        await refreshHotkeyInfo();
        render();
        showUndo('已恢复默认数据库目录', false);
      } catch (err) {
        showUndo(String(err.message || err || '恢复默认目录失败'), false);
      }
    });

    el.btnBackupDbDir.addEventListener('click', async () => {
      const origLabel = el.btnBackupDbDir.textContent;
      el.btnBackupDbDir.disabled = true;
      el.btnBackupDbDir.textContent = '正在备份数据库与附件...';
      try {
        const res = await store.backupDataDir();
        if (res) {
          const attTotal = (res.imageCount || 0) + (res.fileCount || 0) + (res.draftCount || 0);
          el.backupReceiptText.textContent = `已备份 ${res.folderName} · ${formatBytes(res.totalBytes)} (${attTotal} 附件)`;
          el.backupReceiptText.title = res.backupDir;
          el.backupReceipt.classList.remove('hidden');
          showUndo(`已备份至 ${res.folderName}`, false);
        }
      } catch (err) {
        showUndo(String(err.message || err || '备份失败'), false);
      } finally {
        el.btnBackupDbDir.disabled = false;
        el.btnBackupDbDir.textContent = origLabel;
      }
    });

    el.btnOpenLastBackup.addEventListener('click', async () => {
      try {
        await store.openLastBackupDir();
      } catch (err) {
        showUndo(String(err.message || err || '打开备份目录失败'), false);
      }
    });

    el.setThemeSeg.addEventListener('click', async (e) => {
      const btn = e.target.closest('[data-set-theme]');
      if (!btn) return;
      state = await store.updateSettings({ theme: btn.dataset.setTheme });
      render();
    });

    el.setPinToggle.addEventListener('click', async () => {
      state = await store.updateSettings({ alwaysOnTop: !state.settings.alwaysOnTop });
      render();
    });

    el.setTransToggle.addEventListener('click', async () => {
      state = await store.updateSettings({ translucent: !state.settings.translucent });
      render();
    });

    el.setDockToggle.addEventListener('click', async () => {
      const next = state.settings.edgeDockEnabled === false;
      state = await store.updateSettings({ edgeDockEnabled: next });
      render();
    });

    el.setAutostartToggle.addEventListener('click', async () => {
      try {
        autostartEnabled = Boolean(await store.setAutostart(!autostartEnabled));
        renderSettingsView();
        showUndo(autostartEnabled ? '已开启开机自动启动' : '已关闭开机自动启动', false);
      } catch (err) {
        showUndo(String(err.message || err || '切换开机自启失败'), false);
      }
    });

    el.btnCheckUpdate.addEventListener('click', () => {
      if (update.status === 'newer') openUpdatePage();
      else checkUpdate(true);
    });

    el.setUpdateToggle.addEventListener('click', async () => {
      const next = state.settings.updateCheckEnabled === false;
      state = await store.updateSettings({ updateCheckEnabled: next });
      render();
      autoCheckUpdate();
    });

    el.btnUpdateGo.addEventListener('click', openUpdatePage);

    el.btnUpdateSkip.addEventListener('click', async () => {
      state = await store.updateSettings({ skippedUpdate: update.latest });
      renderUpdate();
    });

    el.btnResetWinSize.addEventListener('click', async () => {
      state = await store.resetWindowSize();
      render();
      showUndo('已恢复默认窗口尺寸 340 × 580', false);
    });

    el.keyList.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-key]');
      if (!btn) return;
      setRecording(recordingKey === btn.dataset.key ? '' : btn.dataset.key);
      renderSettingsView();
    });

    el.btnResetKeys.addEventListener('click', resetKeys);

    el.setAlertToggle.addEventListener('click', async () => {
      const next = state.settings.overdueAlertEnabled === false;
      state = await store.updateSettings({ overdueAlertEnabled: next });
      render();
    });

    el.setAlertSoundToggle.addEventListener('click', async () => {
      const next = state.settings.overdueAlertSound === false;
      state = await store.updateSettings({ overdueAlertSound: next });
      render();
    });

    el.btnPreviewAlert.addEventListener('click', async () => {
      try {
        await store.previewOverdueAlert();
      } catch (err) {
        showUndo(String(err.message || err || '没能打开提醒预览'), false);
      }
    });

    el.setVerifyModeSeg.addEventListener('click', async (e) => {
      const btn = e.target.closest('[data-verify-mode]');
      if (!btn) return;
      const mode = btn.dataset.verifyMode;
      if (!['all', 'important', 'off'].includes(mode)) return;
      state = await store.updateSettings({ verifyOnComplete: mode });
      render();
    });

    el.setVerifyRequiredToggle.addEventListener('click', async () => {
      const next = !Boolean(state.settings.verifyRequired);
      state = await store.updateSettings({ verifyRequired: next });
      render();
    });

    function shouldPromptVerify(item) {
      if (!item || item.done) return false;
      const mode = (state && state.settings && state.settings.verifyOnComplete) || 'all';
      if (mode === 'off') return false;
      if (mode === 'important') return Boolean(item.important);
      return true;
    }

    function renderVerifyAttachments() {
      const has = verifyStagedAttachments.length > 0;
      el.verifyAttachList.classList.toggle('hidden', !has);
      el.verifyDropHint.classList.toggle('hidden', has);
      if (!has) {
        el.verifyAttachList.innerHTML = '';
        return;
      }
      el.verifyAttachList.innerHTML = verifyStagedAttachments
        .map(
          (att, idx) => `
          <span class="qa-attach-chip" title="${escapeHtml(att.name)}">
            ${att.kind === 'image' && att.dataUrl
              ? `<img class="qa-attach-thumb" src="${att.dataUrl}" data-verify-pic="${idx}" title="看大图" alt="" />`
              : `<span class="qa-attach-ext">${escapeHtml(getExtLabel(att.name))}</span>`}
            <span class="qa-attach-name">${escapeHtml(att.name)}</span>
            <button type="button" class="qa-attach-rm" data-verify-rm="${idx}" title="移除">×</button>
          </span>
        `
        )
        .join('');
    }

    async function openVerifyModal(id, defaultToast = '') {
      const item = state && state.items.find((x) => x.id === id);
      if (!item) return;
      if (state.settings && state.settings.shaded) {
        state = await store.updateSettings({ shaded: false });
        render();
      }
      verifyModalItemId = id;
      verifyModalDefaultToast = defaultToast;
      verifyStagedAttachments = [];
      verifySubmitting = false;

      const req = Boolean(state.settings && state.settings.verifyRequired);
      el.verifyReqBadge.textContent = req ? '必填' : '选填';
      el.verifyReqBadge.classList.toggle('is-req', req);
      el.verifyTaskTitle.textContent = item.text || '';
      el.verifyNoteInput.value = item.verifyNote || '';
      el.verifyErrorHint.textContent = '';
      el.verifyErrorHint.classList.add('hidden');
      el.btnVerifyConfirm.disabled = false;
      renderVerifyAttachments();

      el.verifyModal.classList.remove('hidden');
      store.setDockEditing(true).catch(() => {});
      requestAnimationFrame(() => {
        el.verifyNoteInput.focus();
        const len = el.verifyNoteInput.value.length;
        el.verifyNoteInput.setSelectionRange(len, len);
      });
    }

    function closeVerifyModal() {
      if (!verifyModalItemId && el.verifyModal.classList.contains('hidden')) return;
      verifyModalItemId = null;
      verifyModalDefaultToast = '';
      verifyStagedAttachments = [];
      verifySubmitting = false;
      el.verifyModal.classList.add('hidden');
      el.verifyNoteInput.value = '';
      el.verifyErrorHint.textContent = '';
      el.verifyErrorHint.classList.add('hidden');
      el.verifyDropzone.classList.remove('drag-hover');
      renderVerifyAttachments();
      store.setDockEditing(isTypingIn(document.activeElement)).catch(() => {});
    }

    async function submitVerifyModal() {
      if (!verifyModalItemId || verifySubmitting) return;
      const note = (el.verifyNoteInput.value || '').trim();
      const req = Boolean(state && state.settings && state.settings.verifyRequired);
      if (req && !note && verifyStagedAttachments.length === 0) {
        el.verifyErrorHint.textContent = '已开启必填校验：请填写验证结论或添加凭证附件后再确认完成';
        el.verifyErrorHint.classList.remove('hidden');
        el.verifyNoteInput.focus();
        return;
      }

      verifySubmitting = true;
      el.btnVerifyConfirm.disabled = true;
      const targetId = verifyModalItemId;
      const defaultToast = verifyModalDefaultToast;
      const prev = state && state.items.find((x) => x.id === targetId);
      const prevSpawnedId = prev ? prev.recurrenceSpawnedId || '' : '';
      const payload = verifyStagedAttachments.map(toBackendPayload);

      try {
        state = await store.completeWithVerify(targetId, note, payload);
        closeVerifyModal();
        render();
        if (historyOpen) refreshReviewAnalytics(reviewRangeDays);

        if (prev && prev.recurrence) {
          const updated = state.items.find((x) => x.id === targetId);
          const newSpawnId = updated ? updated.recurrenceSpawnedId || '' : '';
          if (newSpawnId && newSpawnId !== prevSpawnedId) {
            const spawned = state.items.find((x) => x.id === newSpawnId);
            const dueLabel = spawned && spawned.dueAt ? formatCompactDateTime(spawned.dueAt) : '下一期';
            lastDeletedTagId = null;
            showUndo(`已完成并收尾 · 已自动生成下一期（${dueLabel}）`);
            return;
          }
        }
        lastDeletedTagId = null;
        showUndo(note || payload.length ? '已完成并记录验证结果' : (defaultToast || '已完成'));
      } catch (err) {
        verifySubmitting = false;
        el.btnVerifyConfirm.disabled = false;
        el.verifyErrorHint.textContent = String(err.message || err || '完成收尾失败');
        el.verifyErrorHint.classList.remove('hidden');
      }
    }

    el.verifyBackdrop.addEventListener('click', closeVerifyModal);
    el.btnVerifyClose.addEventListener('click', closeVerifyModal);
    el.btnVerifyCancel.addEventListener('click', closeVerifyModal);
    el.btnVerifyConfirm.addEventListener('click', submitVerifyModal);

    el.verifyNoteInput.addEventListener('input', () => {
      if (!el.verifyErrorHint.classList.contains('hidden')) {
        el.verifyErrorHint.classList.add('hidden');
      }
    });
    el.verifyNoteInput.addEventListener('keydown', (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
        e.preventDefault();
        submitVerifyModal();
      }
    });

    el.btnVerifyPickFile.addEventListener('click', () => el.verifyFileInput.click());
    el.verifyFileInput.addEventListener('change', async (e) => {
      await handleBrowserFiles(e.target.files, 'verify');
      el.verifyFileInput.value = '';
    });
    el.btnVerifyPaste.addEventListener('click', async () => {
      const ok = await pasteFromNativeClipboard('verify');
      if (!ok) showUndo('剪贴板中没有可粘贴的图片或文件', false);
    });
    el.verifyDropzone.addEventListener('dragover', (e) => {
      e.preventDefault();
      el.verifyDropzone.classList.add('drag-hover');
    });
    el.verifyDropzone.addEventListener('dragleave', () => {
      el.verifyDropzone.classList.remove('drag-hover');
    });
    el.verifyDropzone.addEventListener('drop', async (e) => {
      e.preventDefault();
      el.verifyDropzone.classList.remove('drag-hover');
      await handleBrowserFiles(e.dataTransfer?.files, 'verify');
    });
    el.verifyAttachList.addEventListener('click', (e) => {
      const drop = (att) => {
        verifyStagedAttachments = verifyStagedAttachments.filter((a) => a !== att);
        renderVerifyAttachments();
      };
      const rmBtn = e.target.closest('[data-verify-rm]');
      if (rmBtn) {
        drop(verifyStagedAttachments[Number(rmBtn.dataset.verifyRm)]);
        return;
      }
      const pic = e.target.closest('[data-verify-pic]');
      if (!pic) return;
      const att = verifyStagedAttachments[Number(pic.dataset.verifyPic)];
      store.viewImage(att, () => drop(att)).catch(() => showUndo('打不开看图窗口', false));
    });

    async function handleToggleDoneWithFeedback(id, defaultToast = '') {
      const prev = state && state.items.find((x) => x.id === id);
      if (shouldPromptVerify(prev)) {
        await openVerifyModal(id, defaultToast);
        return;
      }
      const prevSpawnedId = prev ? prev.recurrenceSpawnedId || '' : '';
      const wasUndone = Boolean(prev && !prev.done);
      state = await store.toggleDone(id);
      render();
      if (wasUndone && prev && prev.recurrence) {
        const updated = state.items.find((x) => x.id === id);
        const newSpawnId = updated ? updated.recurrenceSpawnedId || '' : '';
        if (newSpawnId && newSpawnId !== prevSpawnedId) {
          const spawned = state.items.find((x) => x.id === newSpawnId);
          const dueLabel = spawned && spawned.dueAt ? formatCompactDateTime(spawned.dueAt) : '下一期';
          lastDeletedTagId = null;
          showUndo(`已完成 · 已自动生成下一期（${dueLabel}）`);
          return;
        }
      }
      if (defaultToast) {
        lastDeletedTagId = null;
        showUndo(defaultToast);
      }
    }

    el.shadeBar.addEventListener('click', async (e) => {
      const doneBtn = e.target.closest('[data-shade-done]');
      if (doneBtn) {
        await handleToggleDoneWithFeedback(doneBtn.dataset.shadeDone, '已完成');
        return;
      }
      if (e.target.closest('[data-expand]')) {
        state = await store.updateSettings({ shaded: false });
        render();
      }
    });

    // 快速录入 + 对称时间步进与预设（默认 17:30）
    const toggleQaTimeBar = () => {
      el.qaTimeBar.classList.toggle('hidden');
      renderQaTimeIndicator();
      renderQaStagedAttachments();
    };
    el.btnToggleQaTime.addEventListener('click', toggleQaTimeBar);
    el.btnToggleQaTimeExpanded.addEventListener('click', toggleQaTimeBar);

    const scheduleSaveMainDraft = () => {
      if (mainDraftSaveTimer) clearTimeout(mainDraftSaveTimer);
      mainDraftSaveTimer = setTimeout(() => {
        mainDraftSaveTimer = null;
        store.saveMainDraft(el.addInput.value || '').catch(() => {});
      }, 220);
    };

    el.addInput.addEventListener('input', () => {
      syncAddInputMode();
      scheduleSaveMainDraft();
    });
    el.addInput.addEventListener('compositionupdate', syncAddInputMode);
    el.addInput.addEventListener('compositionend', () => {
      syncAddInputMode();
      scheduleSaveMainDraft();
    });

    el.addInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) {
        e.preventDefault();
        el.addForm.requestSubmit();
      }
    });

    // 挂载主录入条与明细页的内置 24h 定制时间选择器
    qaTimePicker = new window.TodotTimePicker(el.qaTimeBar, {
      value: qaQuick.dueAt,
      compact: true,
      onChange: (nextVal) => {
        qaQuick.setManualDue(nextVal);
        syncQaQuick();
        renderQaStagedAttachments();
      }
    });

    detailTimePicker = new window.TodotTimePicker(el.detailTimePickerMount, {
      value: defaultDueValue(),
      simple: true,
      slots: ['09:30', '12:00', '15:30', '17:30', '21:00'],
      onPick: () => openWhen(''),
      onChange: async (nextVal) => {
        if (!activeDetailId) return;
        let patch = { dueAt: nextVal };
        if (detailWhenOpen === 'start') {
          patch = { startedAt: nextVal };
        } else if (detailWhenOpen === 'initialDue') {
          patch = { initialDueAt: nextVal };
        }
        state = await store.update(activeDetailId, patch, true);
        render();
      }
    });

    el.addForm.addEventListener('submit', async (e) => {
      e.preventDefault();
      qaQuick.setText(el.addInput.value);
      const { title, notes, dueAt, important, recurrence } = qaQuick;
      if (!title && qaStagedAttachments.length === 0) return;

      try {
        state = await store.add({
          text: title,
          notes,
          dueAt,
          attachments: qaStagedAttachments.map(toBackendPayload),
          important,
          recurrence
        });
        el.addInput.value = '';
        qaQuick.reset();
        syncAddInputMode();
        store.saveMainDraft('').catch(() => {});
        qaStagedAttachments = [];
        el.qaTimeBar.classList.add('hidden');
        if (qaTimePicker) qaTimePicker.closeCalendar();
        render();
      } catch (err) {
        showUndo(String(err.message || err || '添加失败'), false);
      }
    });

    // 点 × 时焦点留在输入框，不打断接着打字
    el.qaParseBar.addEventListener('mousedown', (e) => e.preventDefault());
    el.qaParseBar.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-parse-rm]');
      if (!btn) return;
      qaQuick.reject(btn.dataset.parseRm);
      syncQaQuick();
      el.addInput.focus();
    });

    el.qaAttachList.addEventListener('click', (e) => {
      const drop = (att) => {
        qaStagedAttachments = qaStagedAttachments.filter((a) => a !== att);
        renderQaStagedAttachments();
      };
      const btn = e.target.closest('[data-qa-rm]');
      if (btn) {
        drop(qaStagedAttachments[Number(btn.dataset.qaRm)]);
        return;
      }
      const pic = e.target.closest('[data-qa-pic]');
      if (!pic) return;
      const att = qaStagedAttachments[Number(pic.dataset.qaPic)];
      store.viewImage(att, () => drop(att)).catch(() => showUndo('打不开看图窗口', false));
    });

    // 主输入框支持直接拖入图片和文件
    el.addForm.addEventListener('dragover', (e) => {
      e.preventDefault();
      el.addForm.classList.add('drag-hover');
    });
    el.addForm.addEventListener('dragleave', () => {
      el.addForm.classList.remove('drag-hover');
    });
    el.addForm.addEventListener('drop', async (e) => {
      e.preventDefault();
      el.addForm.classList.remove('drag-hover');
      await handleBrowserFiles(e.dataTransfer?.files, 'main');
    });

    const makeListClickHandler = (fromView) => async (e) => {
      const li = e.target.closest('.todo-item');
      if (!li) return;
      const id = li.dataset.id;
      const act = e.target.closest('[data-act]')?.dataset.act;

      if (act === 'toggle') {
        await handleToggleDoneWithFeedback(id);
        if (historyOpen) refreshReviewAnalytics(reviewRangeDays);
      } else if (act === 'star') {
        state = await store.toggleImportant(id);
        render();
      } else if (act === 'del') {
        lastDeletedTagId = null;
        state = await store.remove(id);
        render();
        if (historyOpen) refreshReviewAnalytics(reviewRangeDays);
        showUndo('已移除待办（历史统计仍留存）');
      } else {
        openDetail(id, fromView);
      }
    };

    const listClick = makeListClickHandler('list');
    el.carryoverList.addEventListener('click', listClick);
    el.activeList.addEventListener('click', listClick);
    el.doneList.addEventListener('click', listClick);
    el.searchResultList.addEventListener('click', makeListClickHandler('search'));
    el.historyItemList.addEventListener('click', makeListClickHandler('history'));

    const bindReorder = (listEl) => {
      listEl.addEventListener('dragstart', (e) => {
        const li = e.target.closest('.todo-item');
        if (!li) return;
        draggedId = li.dataset.id;
        li.classList.add('dragging');
      });

      listEl.addEventListener('dragend', () => {
        draggedId = null;
        document.querySelectorAll('.todo-item.dragging, .todo-item.drag-over').forEach((n) => n.classList.remove('dragging', 'drag-over'));
      });

      listEl.addEventListener('dragover', (e) => {
        const li = e.target.closest('.todo-item');
        if (!li || !draggedId || li.dataset.id === draggedId) return;
        e.preventDefault();
        document.querySelectorAll('.todo-item.drag-over').forEach((n) => n.classList.remove('drag-over'));
        li.classList.add('drag-over');
      });

      listEl.addEventListener('drop', async (e) => {
        const li = e.target.closest('.todo-item');
        if (!li || !draggedId) return;
        e.preventDefault();
        li.classList.remove('drag-over');
        state = await store.reorder(draggedId, li.dataset.id);
        draggedId = null;
        render();
      });
    };

    bindReorder(el.carryoverList);
    bindReorder(el.activeList);

    el.btnToggleDone.addEventListener('click', async () => {
      state = await store.updateSettings({ doneCollapsed: !state.settings.doneCollapsed });
      render();
    });

    // 明细视图事件
    el.btnDetailBack.addEventListener('click', closeDetail);
    el.btnDetailPrev.addEventListener('click', () => stepDetail(-1));
    el.btnDetailNext.addEventListener('click', () => stepDetail(1));
    el.btnDetailNextBar.addEventListener('click', () => stepDetail(1));

    el.btnDetailDone.addEventListener('click', async () => {
      if (!activeDetailId) return;
      await flushPendingDetailEdit();
      await handleToggleDoneWithFeedback(activeDetailId);
    });

    el.detailWhen.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-when]');
      if (btn) openWhen(detailWhenOpen === btn.dataset.when ? '' : btn.dataset.when);
    });
    el.btnDetailWhenDone.addEventListener('click', () => openWhen(''));
    el.btnDetailWhenReset.addEventListener('click', async () => {
      if (!activeDetailId || !state) return;
      const item = state.items.find((x) => x.id === activeDetailId);
      if (!item) return;
      if (detailWhenOpen === 'start' && item.createdAt) {
        state = await store.update(activeDetailId, { startedAt: item.createdAt }, true);
        render();
        showUndo('已还原开始时间为创建时间', false);
      } else if (detailWhenOpen === 'due') {
        const initDue = getEffectiveInitialDueAt(item);
        if (initDue) {
          state = await store.update(activeDetailId, { dueAt: initDue }, true);
          render();
          showUndo('已恢复最终预计为初定时间', false);
        }
      }
    });
    // 点到时间块外面，展开的那样就收起
    el.detailView.addEventListener('mousedown', (e) => {
      if (detailWhenOpen && !el.detailWhen.contains(e.target)) openWhen('');
    });

    el.detailRecurrenceSeg.addEventListener('click', async (e) => {
      const btn = e.target.closest('[data-recur]');
      if (!btn || !activeDetailId) return;
      await flushPendingDetailEdit();
      const rec = btn.dataset.recur || '';
      openWhen('');
      state = await store.update(activeDetailId, { recurrence: rec }, true);
      render();
      const lbl = recurrenceLabel(rec);
      showUndo(lbl ? `已设为「${lbl}」重复，完成后自动生成下一期` : '已取消周期重复', false);
    });

    el.btnDetailStar.addEventListener('click', async () => {
      if (!activeDetailId) return;
      await flushPendingDetailEdit();
      state = await store.toggleImportant(activeDetailId);
      render();
    });

    el.btnDetailDel.addEventListener('click', async () => {
      if (!activeDetailId) return;
      // 丢弃针对即将删除条目的未落盘防抖补丁，避免删后再触发多余更新
      if (detailSaveTimer) {
        clearTimeout(detailSaveTimer);
        detailSaveTimer = null;
      }
      pendingDetailPatch = null;
      const targetId = activeDetailId;
      activeDetailId = null;
      lastRenderedDetailId = null;
      state = await store.remove(targetId);
      render();
      showUndo('已删除一条待办');
    });

    el.detailTitle.addEventListener('input', () => {
      autoResizeTitle();
      if (!activeDetailId) return;
      const val = el.detailTitle.value.trim();
      if (!val) return;
      const cur = state && state.items.find((x) => x.id === activeDetailId);
      if (cur) cur.text = val;
      scheduleDetailEdit(activeDetailId, { text: val });
    });

    el.detailTitle.addEventListener('blur', () => {
      flushPendingDetailEdit();
    });

    el.detailNotes.addEventListener('input', () => {
      if (!activeDetailId) return;
      const val = el.detailNotes.value;
      el.detailNotesLen.textContent = `${val.length} 字`;
      const cur = state && state.items.find((x) => x.id === activeDetailId);
      if (cur) cur.notes = val;
      scheduleDetailEdit(activeDetailId, { notes: val });
    });

    el.detailNotes.addEventListener('blur', () => {
      flushPendingDetailEdit();
    });

    el.detailVerifyNote.addEventListener('input', () => {
      if (!activeDetailId) return;
      const val = el.detailVerifyNote.value;
      el.detailVerifyLen.textContent = `${val.length} 字`;
      const cur = state && state.items.find((x) => x.id === activeDetailId);
      if (cur) cur.verifyNote = val;
      scheduleDetailEdit(activeDetailId, { verifyNote: val });
    });

    el.detailVerifyNote.addEventListener('blur', () => {
      flushPendingDetailEdit();
    });

    window.addEventListener('beforeunload', () => {
      flushPendingDetailEdit();
    });
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'hidden') {
        flushPendingDetailEdit();
      }
    });

    // 附件上传 / 拖拽 / 剪贴板粘贴（支持图片 + 任意文件，主列表与明细页均可直接 Ctrl+V）
    el.btnPickImage.addEventListener('click', () => el.imageFileInput.click());
    el.imageFileInput.addEventListener('change', async (e) => {
      await handleBrowserFiles(e.target.files, 'detail');
      el.imageFileInput.value = '';
    });

    el.btnPasteAttach.addEventListener('click', async () => {
      const ok = await pasteFromNativeClipboard('detail');
      if (!ok) showUndo('剪贴板中没有图片或文件', false);
    });

    el.detailImageDropzone.addEventListener('dragover', (e) => {
      e.preventDefault();
      el.detailImageDropzone.classList.add('drag-hover');
    });

    el.detailImageDropzone.addEventListener('dragleave', () => {
      el.detailImageDropzone.classList.remove('drag-hover');
    });

    el.detailImageDropzone.addEventListener('drop', async (e) => {
      e.preventDefault();
      el.detailImageDropzone.classList.remove('drag-hover');
      await handleBrowserFiles(e.dataTransfer?.files, 'detail');
    });

    document.addEventListener('paste', async (e) => {
      if (!verifyModalItemId && (settingsOpen || notesOpen)) return;
      if (document.activeElement === el.setDbDirInput || document.activeElement === el.searchInput) return;

      const cd = e.clipboardData;
      const dtFiles = [];
      if (cd?.files && cd.files.length) {
        for (const f of cd.files) dtFiles.push(f);
      } else if (cd?.items) {
        for (const it of cd.items) {
          if (it.kind === 'file') {
            const f = it.getAsFile();
            if (f) dtFiles.push(f);
          }
        }
      }

      const plainText = cd?.getData('text/plain') || '';
      const hasFilesType = Array.from(cd?.types || []).includes('Files');
      const targetMode = verifyModalItemId ? 'verify' : activeDetailId ? 'detail' : 'main';

      // 纯文本粘贴直接交由输入框原生处理，零延迟
      if (dtFiles.length === 0 && !hasFilesType && plainText) {
        return;
      }

      if (store.isNative()) {
        e.preventDefault();
        const nativeItems = await nativeClipboardItems(dtFiles);
        if (nativeItems.length > 0) {
          await ingestPreparedAttachments(nativeItems, targetMode);
          return;
        }
        if (dtFiles.length > 0) {
          await handleBrowserFiles(dtFiles, targetMode);
          return;
        }
        if (
          plainText &&
          (document.activeElement === el.addInput ||
            document.activeElement === el.detailTitle ||
            document.activeElement === el.detailNotes ||
            document.activeElement === el.detailVerifyNote ||
            document.activeElement === el.verifyNoteInput)
        ) {
          document.execCommand('insertText', false, plainText);
        }
        return;
      }

      if (dtFiles.length > 0) {
        e.preventDefault();
        await handleBrowserFiles(dtFiles, targetMode);
      }
    });

    el.detailImageGrid.addEventListener('click', async (e) => {
      const rmBtn = e.target.closest('[data-rm-img]');
      if (rmBtn && activeDetailId) {
        e.stopPropagation();
        state = await store.removeImage(activeDetailId, rmBtn.dataset.rmImg);
        render();
        showUndo('已移除图片');
        return;
      }
      const card = e.target.closest('[data-open-img]');
      if (card) viewItemImage(card.dataset.openImg);
    });

    el.detailFileList.addEventListener('click', async (e) => {
      const rmBtn = e.target.closest('[data-rm-file]');
      if (rmBtn && activeDetailId) {
        e.stopPropagation();
        state = await store.removeFile(activeDetailId, rmBtn.dataset.rmFile);
        render();
        showUndo('已移除文件');
        return;
      }
      const row = e.target.closest('[data-open-file]');
      if (row && activeDetailId) {
        const item = state.items.find((x) => x.id === activeDetailId);
        const f = item?.files?.find((x) => x.id === row.dataset.openFile);
        if (f) {
          store.openAttachment('file', f.fileName).catch((err) => {
            showUndo(String(err.message || err || '打开文件失败'), false);
          });
        }
      }
    });

    async function triggerUndoAction() {
      const res = await store.undo();
      if (!res) {
        showUndo('没有可撤销的操作', false);
        return;
      }
      const nextState = res.state || res;
      const remaining = typeof res.remaining === 'number' ? res.remaining : 0;
      state = nextState;
      render();
      if (historyOpen) refreshReviewAnalytics(reviewRangeDays);
      if (remaining > 0) {
        showUndo(`已撤销（还可撤销 ${remaining} 步）`, true);
      } else {
        showUndo('已撤销上一步操作', false);
      }
    }

    el.btnUndo.addEventListener('click', async () => {
      if (lastDeletedTagId) {
        const rid = lastDeletedTagId;
        lastDeletedTagId = null;
        try {
          const payload = await store.restoreTagNote(rid);
          applyTagNotesPayload(payload);
          el.undoBar.classList.add('hidden');
          if (notesOpen) renderNotesView(true);
        } catch (_e) {}
        return;
      }
      await triggerUndoAction();
    });

    window.addEventListener('resize', () => syncAddInputMode());

    window.addEventListener('blur', () => {
      flushActiveNoteNow();
      if (recordingKey) {
        setRecording('');
        renderSettingsView();
      }
    });

    document.addEventListener('keydown', async (e) => {
      if (recordingKey) {
        await recordKey(e);
        return;
      }

      if (verifyModalItemId) {
        if (e.key === 'Escape' && !e.isComposing && e.keyCode !== 229) {
          e.preventDefault();
          closeVerifyModal();
          return;
        }
        if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
          e.preventDefault();
          await submitVerifyModal();
          return;
        }
        if (
          (e.ctrlKey || e.metaKey) &&
          !e.altKey &&
          !e.shiftKey &&
          e.key.toLowerCase() === 'v' &&
          !isTypingIn(e.target) &&
          store.isNative()
        ) {
          e.preventDefault();
          const ok = await pasteFromNativeClipboard('verify');
          if (!ok) showUndo('剪贴板中没有可粘贴的图片或文件', false);
        }
        return;
      }

      if (e.key === 'F11' && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
        e.preventDefault();
        if (!e.repeat) {
          store.toggleMaximize().catch(() => {});
        }
        return;
      }

      const keys = K.current(state ? state.settings : {});
      const pressed = (id) => !e.isComposing && K.matches(e, keys[id], isMacPlatform());
      if (pressed('search')) {
        e.preventDefault();
        await openSearch();
        return;
      }
      if (pressed('newNote')) {
        e.preventDefault();
        if (!e.repeat) await newNotePage();
        return;
      }
      if (notesOpen && pressed('noteToTodo')) {
        e.preventDefault();
        if (!e.repeat) el.btnNoteToTodo.click();
        return;
      }

      const mod = e.ctrlKey || e.metaKey;
      if (notesOpen && !e.altKey) {
        const at = tagNotes.findIndex((n) => n.id === activeNoteTagId);
        let to = -1;
        if (e.ctrlKey && e.key === 'Tab') to = (at + (e.shiftKey ? -1 : 1) + tagNotes.length) % tagNotes.length;
        else if (mod && !e.shiftKey && /^[1-9]$/.test(e.key)) to = Number(e.key) - 1;
        if (to >= 0 || (e.ctrlKey && e.key === 'Tab')) {
          e.preventDefault();
          if (tagNotes[to]) await switchNoteTab(tagNotes[to].id);
          return;
        }
        if (e.key === 'F2' && !renamingTagId) {
          e.preventDefault();
          await flushActiveNoteNow();
          renamingTagId = activeNoteTagId;
          renderNotesView();
          return;
        }
      }

      // 输入法选字时按 Esc 是取消选字，别把整页关了
      if (e.key === 'Escape' && !e.isComposing && e.keyCode !== 229) {
        if (activeDetailId && detailWhenOpen) {
          openWhen('');
        } else if (activeDetailId) {
          closeDetail();
        } else if (settingsOpen) {
          closeSettings();
        } else if (notesOpen) {
          closeNotes();
        } else if (historyOpen) {
          closeHistory();
        } else if (searchOpen) {
          closeSearch();
        } else if (!el.qaTimeBar.classList.contains('hidden')) {
          el.qaTimeBar.classList.add('hidden');
        } else if (quickAddSessionActive && !el.addInput.value.trim() && qaStagedAttachments.length === 0) {
          quickAddSessionActive = false;
          el.addInput.blur();
          try {
            const next = await store.finishQuickAdd(true);
            if (next) {
              state = next;
              render();
            }
          } catch (_err) {}
        } else if (document.activeElement === el.addInput) {
          el.addInput.blur();
        }
        return;
      }

      const editing = isTypingIn(e.target);

      // 非输入框焦点下直接 Ctrl+V / Cmd+V 也能秒粘剪贴板里的图片和文件
      if (
        (e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        e.key.toLowerCase() === 'v' &&
        !editing &&
        !settingsOpen &&
        !notesOpen &&
        store.isNative()
      ) {
        e.preventDefault();
        const ok = await pasteFromNativeClipboard(activeDetailId ? 'detail' : 'main');
        if (!ok) showUndo('剪贴板中没有可粘贴的图片或文件', false);
        return;
      }

      if (activeDetailId) {
        if ((e.altKey && e.key === 'ArrowRight') || (!editing && e.key === 'ArrowRight')) {
          e.preventDefault();
          stepDetail(1);
          return;
        }
        if ((e.altKey && e.key === 'ArrowLeft') || (!editing && e.key === 'ArrowLeft')) {
          e.preventDefault();
          stepDetail(-1);
          return;
        }
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !editing) {
        e.preventDefault();
        lastDeletedTagId = null;
        await triggerUndoAction();
      }
    });
  }

  // 供边缘停靠引擎同步当前吸附边与收起态
  window.__todotDockState = function (info = {}) {
    const edge = info.edge || 'none';
    const retracted = Boolean(info.retracted && edge !== 'none');
    el.widget.classList.toggle('is-dock-retracted', retracted);
    el.widget.classList.toggle('dock-left', edge === 'left');
    el.widget.classList.toggle('dock-right', edge === 'right');
    el.widget.classList.toggle('dock-top', edge === 'top');
  };

  // 窗口铺满或还原了。这里只换按钮，排版跟着窗口宽度自己走
  window.__todotMaximizeState = function (maximized) {
    isMaximized = Boolean(maximized);
    el.widget.classList.toggle('is-maximized', isMaximized);
    el.btnMaximize.classList.toggle('active', isMaximized);
    el.btnMaximize.title = isMaximized ? '还原窗口大小 (F11)' : '全屏铺满窗口 (F11)';
  };

  // 供原生缩放事件同步设置页尺寸读数
  window.__todotWinSize = function (w, h) {
    if (state && state.settings) {
      state.settings.windowWidth = w;
      state.settings.windowHeight = h;
    }
    if (el.setWinSizeMeta) {
      el.setWinSizeMeta.textContent = `${Math.round(w)} × ${Math.round(h)}`;
    }
    if (el.btnResetWinSize) {
      el.btnResetWinSize.disabled = Math.round(w) === 340 && Math.round(h) === 580;
    }
    syncAddInputMode();
  };

  // 录入时按到了自己的全局快捷键：系统先截走了，由 Rust 转告
  window.__todotHotkeyPressed = function (id) {
    if (!recordingKey || !state) return;
    if (id === recordingKey) {
      keepKey();
      return;
    }
    showUndo(`${keyLabel(K.current(state.settings)[id])} 已经给「${K.byId(id).short}」了，换一个`, false);
  };

  // 用快捷键唤出来的：光标直接放到能写字的地方
  window.__todotSummoned = function () {
    if (!state) return;
    requestAnimationFrame(() => {
      if (isTypingIn(document.activeElement)) return;
      if (notesOpen) el.notesEditor.focus();
      else if (!settingsOpen && !historyOpen && !activeDetailId) (searchOpen ? el.searchInput : el.addInput).focus();
    });
  };

  // 供全屏提醒完成/延后任务后即时刷新主清单
  window.__todotSyncState = function (nextState) {
    if (!nextState) return;
    state = nextState;
    if (verifyModalItemId) {
      const cur = (state.items || []).find((x) => x.id === verifyModalItemId);
      if (!cur || cur.done) {
        verifyModalItemId = null;
        verifyStagedAttachments = [];
        verifySubmitting = false;
        el.verifyModal.classList.add('hidden');
      }
    }
    render();
  };

  // 供全屏提醒点击"打开清单"后直达对应任务明细
  window.__todotOpenItem = function (itemId) {
    if (!state) return;
    flushPendingDetailEdit();
    cancelQuickAddSession();
    setRecording('');
    settingsOpen = false;
    historyOpen = false;
    notesOpen = false;
    if (itemId && state.items.some((x) => x.id === itemId)) {
      openWhen('');
      activeDetailId = itemId;
      detailReturnTarget = 'list';
    } else {
      activeDetailId = null;
    }
    render();
  };

  // 供 Rust 原生全局快捷键与系统托盘菜单直接唤起快速输入
  window.__todotQuickAdd = async function (payload = {}) {
    if (!state) return;

    if (payload.state) {
      state = payload.state;
    }

    // 已经聚焦在空输入框时再按一次全局快捷键，无缝切回原窗口
    if (
      payload.alreadyFocused &&
      quickAddSessionActive &&
      !settingsOpen &&
      !historyOpen &&
      !activeDetailId &&
      document.activeElement === el.addInput &&
      !el.addInput.value.trim() &&
      qaStagedAttachments.length === 0
    ) {
      quickAddSessionActive = false;
      el.addInput.blur();
      try {
        const next = await store.finishQuickAdd(true);
        if (next) {
          state = next;
          render();
        }
      } catch (_err) {}
      return;
    }

    quickAddSessionActive = true;
    settingsOpen = false;
    historyOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    el.qaTimeBar.classList.add('hidden');
    render();

    requestAnimationFrame(() => {
      el.addInput.focus();
      el.addInput.select();
      pulseQuickAddInput();
    });
  };

  async function init() {
    state = await store.getState();
    await Promise.all([refreshStorageInfo(), refreshHotkeyInfo(), refreshAutostartInfo()]);
    updateClock();
    setInterval(() => {
      updateClock();
      if (!activeDetailId) render();
    }, 30000);
    bindEvents();
    if (state.settings && state.settings.mainDraftText) {
      el.addInput.value = state.settings.mainDraftText;
    }
    render();
    syncAddInputMode();

    // 等界面先出来再去问；开机自启时网络常常还没好，所以每小时看一眼到没到点
    try {
      appVersion = await store.getVersion();
    } catch (_e) {}
    renderUpdate();
    setTimeout(autoCheckUpdate, 5000);
    setInterval(autoCheckUpdate, 60 * 60 * 1000);
  }

  init();
})();
