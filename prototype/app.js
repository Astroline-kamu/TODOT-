/**
 * 清序 // 朴素科幻桌面小清单 — 交互控制
 * 支持：每条时间（自动时间戳 + 计划时间）、点击进入明细编辑、图片上传/拖拽/Ctrl+V 粘贴与预览。
 */

(function () {
  'use strict';

  const store = window.TodoStore;
  const { pad2, offsetDate, defaultDueValue, shiftLocalDateTime } = window.TodoTimeUtils;

  let state = null;
  let storageInfo = null;
  let settingsOpen = false;
  let historyOpen = false;
  let selectedHistoryDate = '';
  let detailReturnTarget = 'list';
  let activeDetailId = null;
  let lastRenderedDetailId = null;
  let activeLightboxImageId = null;
  let qaDueValue = defaultDueValue();
  let draggedId = null;
  let undoTimer = null;

  const $ = (id) => document.getElementById(id);
  const el = {
    widget: $('todoWidget'),
    header: $('widgetHeader'),
    dateText: $('dateText'),
    clockText: $('clockText'),
    dayLightRail: $('dayLightRail'),
    dayLightFill: $('dayLightFill'),
    dayLightTip: $('dayLightTip'),
    btnPin: $('btnPin'),
    btnShade: $('btnShade'),
    btnTheme: $('btnTheme'),
    shadeBar: $('shadeBar'),

    listView: $('listView'),
    addForm: $('addForm'),
    addInput: $('addInput'),
    btnToggleQaTime: $('btnToggleQaTime'),
    qaTimeBadge: $('qaTimeBadge'),
    qaTimeBar: $('qaTimeBar'),
    qaTimeStepper: $('qaTimeStepper'),
    qaTimeCenter: $('qaTimeCenter'),
    qaTimeDate: $('qaTimeDate'),
    qaTimeHm: $('qaTimeHm'),
    qaTimePresets: $('qaTimePresets'),
    qaTimeInput: $('qaTimeInput'),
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
    btnOpenHistory: $('btnOpenHistory'),
    btnTranslucent: $('btnTranslucent'),
    btnOpenSettings: $('btnOpenSettings'),

    historyView: $('historyView'),
    btnHistoryBack: $('btnHistoryBack'),
    historyDaysBadge: $('historyDaysBadge'),
    historyDayList: $('historyDayList'),
    historyDaySummary: $('historyDaySummary'),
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
    setDbDefaultNote: $('setDbDefaultNote'),
    setThemeSeg: $('setThemeSeg'),
    setPinToggle: $('setPinToggle'),
    setTransToggle: $('setTransToggle'),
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
    detailCarryTag: $('detailCarryTag'),
    detailTimeStepper: $('detailTimeStepper'),
    detailTimeCenter: $('detailTimeCenter'),
    detailTimeDate: $('detailTimeDate'),
    detailTimeHm: $('detailTimeHm'),
    detailTimePresets: $('detailTimePresets'),
    detailDueInput: $('detailDueInput'),
    detailCreatedText: $('detailCreatedText'),
    detailDueFullText: $('detailDueFullText'),
    detailCompletedText: $('detailCompletedText'),
    detailNotes: $('detailNotes'),
    detailNotesLen: $('detailNotesLen'),
    detailImageDropzone: $('detailImageDropzone'),
    detailImageCount: $('detailImageCount'),
    detailImageGrid: $('detailImageGrid'),
    btnPickImage: $('btnPickImage'),
    imageFileInput: $('imageFileInput'),
    detailFooter: $('detailFooter'),
    btnDetailNextBar: $('btnDetailNextBar'),
    detailNextTitle: $('detailNextTitle'),

    imageLightbox: $('imageLightbox'),
    lightboxImg: $('lightboxImg'),
    lightboxCaption: $('lightboxCaption'),
    btnLightboxClose: $('btnLightboxClose'),
    btnLightboxDel: $('btnLightboxDel'),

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

  const DAY_COLOR_STOPS = [
    { t: 0.0, rgb: [44, 184, 168] },
    { t: 0.5, rgb: [223, 186, 69] },
    { t: 17.5 / 24, rgb: [230, 99, 55] },
    { t: 1.0, rgb: [209, 56, 56] }
  ];

  function colorAtDayFraction(frac) {
    const t = Math.max(0, Math.min(1, frac));
    for (let i = 0; i < DAY_COLOR_STOPS.length - 1; i++) {
      const a = DAY_COLOR_STOPS[i];
      const b = DAY_COLOR_STOPS[i + 1];
      if (t <= b.t) {
        const local = b.t === a.t ? 0 : (t - a.t) / (b.t - a.t);
        const r = Math.round(a.rgb[0] + (b.rgb[0] - a.rgb[0]) * local);
        const g = Math.round(a.rgb[1] + (b.rgb[1] - a.rgb[1]) * local);
        const bl = Math.round(a.rgb[2] + (b.rgb[2] - a.rgb[2]) * local);
        return `rgb(${r}, ${g}, ${bl})`;
      }
    }
    return 'rgb(220, 38, 38)';
  }

  function dayFractionOfDate(dt) {
    if (!dt) return 0.5;
    return (dt.getHours() * 60 + dt.getMinutes()) / 1440;
  }

  function updateDayLightBar() {
    const now = new Date();
    const frac = (now.getHours() * 60 + now.getMinutes() + now.getSeconds() / 60) / 1440;
    const pctStr = `${(frac * 100).toFixed(2)}%`;
    const curColor = colorAtDayFraction(frac);
    el.dayLightRail.style.setProperty('--day-pct', pctStr);
    el.dayLightRail.style.setProperty('--day-color', curColor);
    el.dayLightRail.title = `今日已过 ${pad2(now.getHours())}:${pad2(now.getMinutes())} (${(frac * 100).toFixed(1)}%)`;
  }

  function updateClock() {
    const d = new Date();
    el.dateText.textContent = `${pad2(d.getMonth() + 1)}.${pad2(d.getDate())}`;
    el.clockText.textContent = `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
    updateDayLightBar();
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
    return Math.round((new Date(y2, m2 - 1, d2) - new Date(y1, m1 - 1, d1)) / 86400000);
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

  function formatFullStamp(str) {
    if (!str || !str.includes('T')) return '--';
    return str.replace('T', ' ');
  }

  function getItemTimeInfo(item) {
    const now = new Date();
    const dueDt = parseLocalDateTime(item.dueAt);
    const overdue = Boolean(dueDt && !item.done && dueDt.getTime() < now.getTime());
    return {
      createdShort: formatShortStamp(item.createdAt) || '--:--',
      dueShort: item.dueAt ? formatShortStamp(item.dueAt) : '--:--',
      completedShort: item.done && item.completedAt ? formatShortStamp(item.completedAt) : '',
      overdue,
      text: item.dueAt ? formatCompactDateTime(item.dueAt) : formatCompactDateTime(item.createdAt)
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

  function resolvePresetTime(key) {
    if (key === '1200') return offsetDate(0, 12, 0, 0);
    if (key === '1730') return offsetDate(0, 17, 30, 0);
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

  // 图片压缩为适中分辨率，避免原型阶段撑爆浏览器 localStorage
  function compressImageFile(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onerror = () => reject(new Error('读取图片失败'));
      reader.onload = () => {
        const img = new Image();
        img.onerror = () => reject(new Error('不支持的图片格式'));
        img.onload = () => {
          const maxDim = 1200;
          let { width, height } = img;
          if (width > maxDim || height > maxDim) {
            const scale = maxDim / Math.max(width, height);
            width = Math.round(width * scale);
            height = Math.round(height * scale);
          }
          const canvas = document.createElement('canvas');
          canvas.width = width;
          canvas.height = height;
          const ctx = canvas.getContext('2d');
          ctx.drawImage(img, 0, 0, width, height);
          const mime = file.type === 'image/png' && width * height < 400000 ? 'image/png' : 'image/jpeg';
          const dataUrl = canvas.toDataURL(mime, 0.82);
          resolve({ name: file.name || `screenshot-${Date.now()}.jpg`, dataUrl });
        };
        img.src = reader.result;
      };
      reader.readAsDataURL(file);
    });
  }

  async function handleImageFiles(files) {
    if (!activeDetailId || !files || !files.length) return;
    const valid = Array.from(files).filter((f) => f.type && f.type.startsWith('image/'));
    if (!valid.length) return;
    for (const file of valid) {
      try {
        const compressed = await compressImageFile(file);
        state = await store.addImage(activeDetailId, compressed);
        render();
      } catch (err) {
        showUndo(err.message || '上传失败', false);
        break;
      }
    }
  }

  /* ========================================================================
     渲染逻辑
     ======================================================================== */
  function buildCardTimeBar(item) {
    if (!item.dueAt) return '';
    if (item.done) {
      return `<div class="card-time-rail"><div class="card-time-fill" style="width:100%;background:var(--done);opacity:0.35"></div></div>`;
    }
    const startDt = parseLocalDateTime(item.createdAt) || new Date();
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
    const startColor = colorAtDayFraction(dayFractionOfDate(startDt));
    const endColor = colorAtDayFraction(dayFractionOfDate(endDt));
    return `<div class="card-time-rail"><div class="card-time-fill" style="width:${(ratio * 100).toFixed(1)}%;background:linear-gradient(90deg, ${startColor} 0%, ${endColor} 100%)"></div></div>`;
  }

  function itemHtml(item, idx, options = {}) {
    const today = todayDateStr();
    const carry = !item.done && isCarryoverItem(item, today);
    const cDate = item.createdDate || extractDate(item.createdAt);
    const carryDays = carry && cDate ? Math.max(1, daysBetweenDates(cDate, today)) : 0;
    const numStr = !item.done && options.showIndex !== false ? `<span class="item-index">${pad2(idx + 1)}</span>` : '';
    const ti = getItemTimeInfo(item);
    const hasNotes = Boolean(item.notes && item.notes.trim());
    const imgCount = Array.isArray(item.images) ? item.images.length : 0;

    return `
      <li class="todo-item ${item.done ? 'is-done' : ''} ${item.important && !item.done ? 'is-important' : ''} ${carry ? 'is-carryover' : ''}" data-id="${item.id}" draggable="${!item.done && options.draggable !== false}">
        ${numStr}
        <button type="button" class="check-btn ${item.done ? 'checked' : ''}" data-act="toggle" aria-label="完成">
          <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="20 6 9 17 4 12"></polyline>
          </svg>
        </button>

        <div class="todo-main">
          <span class="todo-text">${escapeHtml(item.text)}</span>
          <div class="todo-subline">
            ${carry ? `<span class="sub-carry-tag">遗留${carryDays}天</span>` : ''}
            <span class="sub-time" title="创建时间">${escapeHtml(ti.createdShort)}</span>
            ${item.dueAt ? `<span class="sub-sep">→</span><span class="sub-time ${ti.overdue ? 'is-overdue' : 'is-scheduled'}" title="预计截止">${escapeHtml(ti.dueShort)}</span>` : ''}
            ${ti.completedShort ? `<span class="sub-time is-completed" title="完成时间">✓ ${escapeHtml(ti.completedShort)}</span>` : ''}
            ${hasNotes ? `<span class="sub-badge" title="包含明细">≡</span>` : ''}
            ${imgCount > 0 ? `<span class="sub-badge" title="包含 ${imgCount} 张图片">◫ ${imgCount}</span>` : ''}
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
    if (!qaDueValue) qaDueValue = defaultDueValue();
    const parts = splitTimeParts(qaDueValue);
    el.btnToggleQaTime.classList.add('has-time');
    const shortBadge = parts.dateLabel.startsWith('今天') ? parts.hm : `${parts.dateLabel.replace('明天 ', '明')} ${parts.hm}`;
    el.qaTimeBadge.textContent = shortBadge;
    el.qaTimeBadge.classList.remove('hidden');
    el.qaTimeDate.textContent = parts.dateLabel;
    el.qaTimeHm.textContent = parts.hm;
    el.qaTimeCenter.classList.toggle('is-overdue', parts.overdue);
    el.qaTimeInput.value = qaDueValue;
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

  function stepDetail(delta) {
    if (!activeDetailId || !state) return;
    const ordered = getOrderedAll();
    if (ordered.length <= 1) return;
    const idx = ordered.findIndex((x) => x.id === activeDetailId);
    if (idx === -1) return;
    const nextIdx = (idx + delta + ordered.length) % ordered.length;
    activeDetailId = ordered[nextIdx].id;
    closeLightbox();
    render();
    if (el.detailScroll) el.detailScroll.scrollTop = 0;
  }

  function renderDetailView() {
    const ordered = getOrderedAll();
    const idx = ordered.findIndex((x) => x.id === activeDetailId);
    const item = idx >= 0 ? ordered[idx] : null;
    if (!item) {
      activeDetailId = null;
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

    if (canSwitch) {
      const nextItem = ordered[(idx + 1) % total];
      el.detailNextTitle.textContent = nextItem.text;
    } else {
      el.detailNextTitle.textContent = '暂无更多条目';
    }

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

    const today = todayDateStr();
    const carry = isCarryoverItem(item, today);
    const cDate = item.createdDate || extractDate(item.createdAt);
    const carryDays = carry && cDate ? Math.max(1, daysBetweenDates(cDate, today)) : 0;
    el.detailCarryTag.textContent = carry ? `历史遗留 ${carryDays} 天` : item.done ? '已完成' : '';
    el.detailCarryTag.className = `block-meta ${carry ? 'is-overdue' : ''}`;

    const effectiveDue = item.dueAt || defaultDueValue();
    const parts = splitTimeParts(effectiveDue);
    const isOverdue = !item.done && Boolean(item.dueAt) && parts.overdue;
    el.detailTimeDate.textContent = isOverdue ? `超时 · ${parts.dateLabel}` : parts.dateLabel;
    el.detailTimeHm.textContent = parts.hm;
    el.detailTimeCenter.classList.toggle('is-overdue', isOverdue);

    const today1200 = resolvePresetTime('1200');
    const today1730 = resolvePresetTime('1730');
    el.detailTimePresets.querySelectorAll('[data-dpreset]').forEach((btn) => {
      const k = btn.dataset.dpreset;
      const isAct = (k === '1200' && item.dueAt === today1200) || (k === '1730' && item.dueAt === today1730);
      btn.classList.toggle('active', isAct);
    });

    if (switchedItem) {
      el.detailDueInput.classList.add('hidden');
    }
    if (switchedItem || document.activeElement !== el.detailDueInput) {
      el.detailDueInput.value = item.dueAt || effectiveDue;
    }
    el.detailCreatedText.textContent = formatFullStamp(item.createdAt);
    el.detailDueFullText.textContent = item.dueAt ? formatFullStamp(item.dueAt) : '未设定';
    el.detailDueFullText.className = `life-val ${isOverdue ? 'is-overdue' : ''}`;
    el.detailCompletedText.textContent = item.done && item.completedAt ? formatFullStamp(item.completedAt) : '未完成';
    el.detailCompletedText.className = `life-val ${item.done ? 'is-done' : ''}`;

    const imgs = item.images || [];
    el.detailImageCount.textContent = `${imgs.length} 张`;
    el.detailImageGrid.innerHTML = imgs
      .map(
        (img) => `
      <div class="img-thumb-card" data-open-img="${img.id}" title="点击查看大图">
        <img src="${img.dataUrl}" alt="${escapeHtml(img.name)}" />
        <button type="button" class="img-rm-btn" data-rm-img="${img.id}" title="移除图片">×</button>
      </div>
    `
      )
      .join('');
  }

  function render() {
    if (!state) return;
    const s = state.settings;

    document.documentElement.setAttribute('data-theme', s.theme === 'ceramic' ? 'ceramic' : 'graphite');
    el.btnPin.classList.toggle('active', Boolean(s.alwaysOnTop));
    el.btnTranslucent.classList.toggle('active', Boolean(s.translucent));
    el.btnTranslucent.textContent = s.translucent ? '毛玻璃' : '实底';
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

    // 收起态
    if (s.shaded) {
      el.listView.classList.add('hidden');
      el.detailView.classList.add('hidden');
      el.settingsView.classList.add('hidden');
      el.historyView.classList.add('hidden');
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
      el.settingsView.classList.remove('hidden');
      renderSettingsView();
      return;
    }

    el.settingsView.classList.add('hidden');
    const inDetail = Boolean(activeDetailId && state.items.some((x) => x.id === activeDetailId));
    if (inDetail) {
      el.listView.classList.add('hidden');
      el.historyView.classList.add('hidden');
      el.detailView.classList.remove('hidden');
      renderDetailView();
      return;
    }

    el.detailView.classList.add('hidden');
    if (historyOpen) {
      el.listView.classList.add('hidden');
      el.historyView.classList.remove('hidden');
      renderHistoryView();
      return;
    }

    el.historyView.classList.add('hidden');
    el.listView.classList.remove('hidden');

    renderQaTimeIndicator();
    const hasCarry = carryover.length > 0;
    el.carryoverSection.classList.toggle('hidden', !hasCarry);
    if (hasCarry) {
      el.carryoverLabel.textContent = `遗留未完成 ${pad2(carryover.length)}`;
      el.carryoverList.innerHTML = carryover.map((it, idx) => itemHtml(it, idx)).join('');
    }
    el.todayHead.classList.toggle('hidden', !hasCarry || todayActive.length === 0);
    el.todayLabel.textContent = `今日待办 ${pad2(todayActive.length)}`;
    el.activeList.innerHTML = todayActive.map((it, idx) => itemHtml(it, idx + carryover.length)).join('');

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

  function renderSettingsView() {
    const s = state.settings;
    if (storageInfo) {
      el.setPlatformBadge.textContent = storageInfo.platform === 'macOS' ? 'macOS' : 'WIN';
      el.setDbSize.textContent = `SQLite · ${formatBytes(storageInfo.dbSizeBytes)}`;
      if (document.activeElement !== el.setDbDirInput) el.setDbDirInput.value = storageInfo.dbDir;
      el.setDbFileHint.textContent = storageInfo.dbFile;
      el.btnResetDbDir.disabled = Boolean(storageInfo.isDefault);
    }
    el.setThemeSeg.querySelectorAll('[data-set-theme]').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.setTheme === s.theme);
    });
    el.setPinToggle.classList.toggle('active', Boolean(s.alwaysOnTop));
    el.setPinToggle.textContent = s.alwaysOnTop ? '已置顶' : '未置顶';
    el.setTransToggle.classList.toggle('active', Boolean(s.translucent));
    el.setTransToggle.textContent = s.translucent ? '已开启' : '已关闭';
    el.statDays.textContent = pad2((state.dailyLogs && state.dailyLogs.length) || 1);
    el.statActive.textContent = pad2(state.items.filter((x) => !x.done).length);
    el.statDone.textContent = pad2(state.items.filter((x) => x.done).length);
    el.statImages.textContent = pad2(state.items.reduce((a, x) => a + (x.images ? x.images.length : 0), 0));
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

  function renderHistoryView() {
    const logs = Array.isArray(state.dailyLogs) && state.dailyLogs.length
      ? state.dailyLogs
      : [{ date: todayDateStr(), createdCount: 0, completedCount: 0, carryoverCount: 0, pendingCount: 0 }];
    if (!selectedHistoryDate || !logs.some((l) => l.date === selectedHistoryDate)) {
      selectedHistoryDate = logs[0].date;
    }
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
    const curLog = logs.find((l) => l.date === selectedHistoryDate) || logs[0];
    el.historyDaySummary.innerHTML = `
      <div class="h-stat"><span class="h-stat-num">${pad2(curLog.createdCount)}</span><span class="h-stat-lbl">当日新建</span></div>
      <div class="h-stat"><span class="h-stat-num is-done">${pad2(curLog.completedCount)}</span><span class="h-stat-lbl">当日完成</span></div>
      <div class="h-stat"><span class="h-stat-num is-signal">${pad2(curLog.carryoverCount)}</span><span class="h-stat-lbl">历史遗留</span></div>
      <div class="h-stat"><span class="h-stat-num">${pad2(curLog.pendingCount)}</span><span class="h-stat-lbl">日末待办</span></div>
    `;
    const d = selectedHistoryDate;
    const dayItems = state.items
      .filter((it) => {
        const cDate = it.createdDate || extractDate(it.createdAt);
        const doneDate = it.completedDate || extractDate(it.completedAt);
        if (cDate === d || doneDate === d) return true;
        return Boolean(cDate && cDate < d && (!it.done || (doneDate && doneDate >= d)));
      })
      .sort((a, b) => (a.done !== b.done ? (a.done ? 1 : -1) : (a.createdAt || '').localeCompare(b.createdAt || '')));
    el.historyItemList.innerHTML = dayItems.length
      ? dayItems.map((it, idx) => itemHtml(it, idx, { showIndex: false, draggable: false })).join('')
      : `<div class="empty-tip" style="padding:36px 12px"><p class="empty-title">当日暂无任务记录</p></div>`;
  }

  function openHistory() {
    historyOpen = true;
    settingsOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    closeLightbox();
    render();
  }

  function closeHistory() {
    historyOpen = false;
    render();
  }

  async function openSettings() {
    settingsOpen = true;
    historyOpen = false;
    activeDetailId = null;
    lastRenderedDetailId = null;
    closeLightbox();
    storageInfo = await store.getStorageInfo();
    render();
  }

  function closeSettings() {
    settingsOpen = false;
    render();
  }

  function openDetail(id, fromView = 'list') {
    detailReturnTarget = fromView;
    settingsOpen = false;
    activeDetailId = id;
    render();
  }

  function closeDetail() {
    activeDetailId = null;
    lastRenderedDetailId = null;
    historyOpen = detailReturnTarget === 'history';
    closeLightbox();
    render();
  }

  function openLightbox(imageId) {
    const item = state.items.find((x) => x.id === activeDetailId);
    const img = item?.images?.find((i) => i.id === imageId);
    if (!img) return;
    activeLightboxImageId = imageId;
    el.lightboxImg.src = img.dataUrl;
    el.lightboxCaption.textContent = `${img.name} · ${formatCompactDateTime(img.addedAt)}`;
    el.imageLightbox.classList.remove('hidden');
  }

  function closeLightbox() {
    activeLightboxImageId = null;
    el.imageLightbox.classList.add('hidden');
    el.lightboxImg.src = '';
  }

  /* ========================================================================
     窗口拖动与事件绑定
     ======================================================================== */
  function setupDragWindow() {
    let dragging = false;
    let sx = 0, sy = 0, ox = 0, oy = 0;

    el.header.addEventListener('mousedown', (e) => {
      if (window.innerWidth <= 420 || e.target.closest('button')) return;
      const r = el.widget.getBoundingClientRect();
      dragging = true;
      sx = e.clientX;
      sy = e.clientY;
      ox = r.left;
      oy = r.top;
      el.widget.classList.add('is-dragging');
      el.widget.style.position = 'fixed';
      el.widget.style.left = `${ox}px`;
      el.widget.style.top = `${oy}px`;
    });

    window.addEventListener('mousemove', (e) => {
      if (!dragging) return;
      const x = Math.max(8, Math.min(window.innerWidth - el.widget.offsetWidth - 8, ox + e.clientX - sx));
      const y = Math.max(8, Math.min(window.innerHeight - 60, oy + e.clientY - sy));
      el.widget.style.left = `${x}px`;
      el.widget.style.top = `${y}px`;
    });

    window.addEventListener('mouseup', () => {
      if (!dragging) return;
      dragging = false;
      el.widget.classList.remove('is-dragging');
    });
  }

  function bindEvents() {
    setupDragWindow();

    // 顶部 3 开关
    el.btnPin.addEventListener('click', async () => {
      state = await store.updateSettings({ alwaysOnTop: !state.settings.alwaysOnTop });
      render();
    });

    el.btnShade.addEventListener('click', async () => {
      closeLightbox();
      state = await store.updateSettings({ shaded: !state.settings.shaded });
      render();
    });

    el.btnTheme.addEventListener('click', async () => {
      const next = state.settings.theme === 'ceramic' ? 'graphite' : 'ceramic';
      state = await store.updateSettings({ theme: next });
      render();
    });

    el.btnTranslucent.addEventListener('click', async () => {
      state = await store.updateSettings({ translucent: !state.settings.translucent });
      render();
    });

    el.btnOpenHistory.addEventListener('click', openHistory);
    el.btnHistoryBack.addEventListener('click', closeHistory);
    el.historyDayList.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-hdate]');
      if (!btn) return;
      selectedHistoryDate = btn.dataset.hdate;
      renderHistoryView();
    });

    el.btnOpenSettings.addEventListener('click', openSettings);
    el.btnSettingsBack.addEventListener('click', closeSettings);

    el.btnApplyDbDir.addEventListener('click', async () => {
      const val = el.setDbDirInput.value.trim();
      if (!val) return;
      const res = await store.setDataDir(val);
      state = res.state;
      storageInfo = res.storage;
      render();
      showUndo('原型中已模拟更新路径（Rust 桌面版将真实写入磁盘）', false);
    });

    el.btnPickDbDir.addEventListener('click', () => showUndo('Rust 桌面版中将呼出系统原生文件夹选择器', false));
    el.btnOpenDbDir.addEventListener('click', () => showUndo('Rust 桌面版中将打开资源管理器 / Finder', false));

    el.btnResetDbDir.addEventListener('click', async () => {
      const res = await store.resetDataDir();
      state = res.state;
      storageInfo = res.storage;
      render();
      showUndo('已恢复默认路径', false);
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

    el.shadeBar.addEventListener('click', async (e) => {
      const doneBtn = e.target.closest('[data-shade-done]');
      if (doneBtn) {
        state = await store.toggleDone(doneBtn.dataset.shadeDone);
        render();
        showUndo('已完成');
        return;
      }
      if (e.target.closest('[data-expand]')) {
        state = await store.updateSettings({ shaded: false });
        render();
      }
    });

    // 快速录入 + 对称时间步进与预设（默认 17:30）
    el.btnToggleQaTime.addEventListener('click', () => {
      el.qaTimeBar.classList.toggle('hidden');
      renderQaTimeIndicator();
    });

    el.qaTimeStepper.addEventListener('click', (e) => {
      const stepBtn = e.target.closest('[data-qstep]');
      if (!stepBtn) return;
      qaDueValue = shiftLocalDateTime(qaDueValue, Number(stepBtn.dataset.qstep));
      renderQaTimeIndicator();
    });

    el.qaTimeCenter.addEventListener('click', () => {
      el.qaTimeInput.classList.toggle('hidden');
      if (!el.qaTimeInput.classList.contains('hidden')) el.qaTimeInput.focus();
    });

    el.qaTimePresets.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-qpreset]');
      if (!btn) return;
      if (btn.dataset.qpreset === 'custom') {
        el.qaTimeInput.classList.toggle('hidden');
        if (!el.qaTimeInput.classList.contains('hidden')) el.qaTimeInput.focus();
        return;
      }
      qaDueValue = resolvePresetTime(btn.dataset.qpreset);
      renderQaTimeIndicator();
      el.addInput.focus();
    });

    el.qaTimeInput.addEventListener('change', () => {
      if (el.qaTimeInput.value) qaDueValue = el.qaTimeInput.value;
      renderQaTimeIndicator();
    });

    el.addForm.addEventListener('submit', async (e) => {
      e.preventDefault();
      const val = el.addInput.value.trim();
      if (!val) return;
      state = await store.add({ text: val, dueAt: qaDueValue || defaultDueValue() });
      el.addInput.value = '';
      qaDueValue = defaultDueValue();
      el.qaTimeBar.classList.add('hidden');
      el.qaTimeInput.classList.add('hidden');
      render();
    });

    const makeListClickHandler = (fromView) => async (e) => {
      const li = e.target.closest('.todo-item');
      if (!li) return;
      const id = li.dataset.id;
      const act = e.target.closest('[data-act]')?.dataset.act;

      if (act === 'toggle') {
        state = await store.toggleDone(id);
        render();
      } else if (act === 'star') {
        state = await store.toggleImportant(id);
        render();
      } else if (act === 'del') {
        state = await store.remove(id);
        render();
        showUndo('已移除待办（历史统计仍留存）');
      } else {
        openDetail(id, fromView);
      }
    };

    const listClick = makeListClickHandler('list');
    el.carryoverList.addEventListener('click', listClick);
    el.activeList.addEventListener('click', listClick);
    el.doneList.addEventListener('click', listClick);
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
      state = await store.toggleDone(activeDetailId);
      render();
    });

    el.btnDetailStar.addEventListener('click', async () => {
      if (!activeDetailId) return;
      state = await store.toggleImportant(activeDetailId);
      render();
    });

    el.btnDetailDel.addEventListener('click', async () => {
      if (!activeDetailId) return;
      const targetId = activeDetailId;
      activeDetailId = null;
      state = await store.remove(targetId);
      render();
      showUndo('已删除一条待办');
    });

    el.detailTitle.addEventListener('input', async () => {
      autoResizeTitle();
      if (!activeDetailId) return;
      const val = el.detailTitle.value.trim();
      if (!val) return;
      state = await store.update(activeDetailId, { text: val });
    });

    el.detailNotes.addEventListener('input', async () => {
      if (!activeDetailId) return;
      const val = el.detailNotes.value;
      el.detailNotesLen.textContent = `${val.length} 字`;
      state = await store.update(activeDetailId, { notes: val });
    });

    el.detailTimeStepper.addEventListener('click', async (e) => {
      const stepBtn = e.target.closest('[data-dstep]');
      if (!stepBtn || !activeDetailId) return;
      const cur = state.items.find((x) => x.id === activeDetailId);
      const base = cur && cur.dueAt ? cur.dueAt : defaultDueValue();
      const nextDue = shiftLocalDateTime(base, Number(stepBtn.dataset.dstep));
      state = await store.update(activeDetailId, { dueAt: nextDue }, true);
      el.detailDueInput.value = nextDue;
      render();
    });

    el.detailTimeCenter.addEventListener('click', () => {
      el.detailDueInput.classList.toggle('hidden');
      if (!el.detailDueInput.classList.contains('hidden')) el.detailDueInput.focus();
    });

    el.detailTimePresets.addEventListener('click', async (e) => {
      const btn = e.target.closest('[data-dpreset]');
      if (!btn || !activeDetailId) return;
      if (btn.dataset.dpreset === 'custom') {
        el.detailDueInput.classList.toggle('hidden');
        if (!el.detailDueInput.classList.contains('hidden')) el.detailDueInput.focus();
        return;
      }
      const nextDue = resolvePresetTime(btn.dataset.dpreset);
      state = await store.update(activeDetailId, { dueAt: nextDue }, true);
      el.detailDueInput.value = nextDue;
      render();
    });

    el.detailDueInput.addEventListener('change', async () => {
      if (!activeDetailId) return;
      state = await store.update(activeDetailId, { dueAt: el.detailDueInput.value || defaultDueValue() }, true);
      render();
    });

    // 图片上传：点击选择 / 拖拽上传 / Ctrl+V 粘贴截图
    el.btnPickImage.addEventListener('click', () => el.imageFileInput.click());
    el.imageFileInput.addEventListener('change', async (e) => {
      await handleImageFiles(e.target.files);
      el.imageFileInput.value = '';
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
      await handleImageFiles(e.dataTransfer?.files);
    });

    document.addEventListener('paste', async (e) => {
      if (!activeDetailId) return;
      const items = e.clipboardData?.items;
      if (!items) return;
      const files = [];
      for (const it of items) {
        if (it.type && it.type.startsWith('image/')) {
          const f = it.getAsFile();
          if (f) files.push(f);
        }
      }
      if (files.length) {
        e.preventDefault();
        await handleImageFiles(files);
        showUndo(`已粘贴 ${files.length} 张图片`, false);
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
      if (card) openLightbox(card.dataset.openImg);
    });

    // Lightbox 操作
    el.btnLightboxClose.addEventListener('click', closeLightbox);
    el.imageLightbox.addEventListener('click', (e) => {
      if (e.target === el.imageLightbox || e.target.classList.contains('lightbox-stage')) closeLightbox();
    });
    el.btnLightboxDel.addEventListener('click', async () => {
      if (!activeDetailId || !activeLightboxImageId) return;
      const imgId = activeLightboxImageId;
      closeLightbox();
      state = await store.removeImage(activeDetailId, imgId);
      render();
      showUndo('已删除图片');
    });

    // 撤销与快捷键
    el.btnUndo.addEventListener('click', async () => {
      const prev = await store.undo();
      if (prev) {
        state = prev;
        el.undoBar.classList.add('hidden');
        render();
      }
    });

    document.addEventListener('keydown', async (e) => {
      if (e.key === 'Escape') {
        if (!el.imageLightbox.classList.contains('hidden')) {
          closeLightbox();
        } else if (activeDetailId) {
          closeDetail();
        } else if (settingsOpen) {
          closeSettings();
        } else if (historyOpen) {
          closeHistory();
        } else if (!el.qaTimeBar.classList.contains('hidden')) {
          el.qaTimeBar.classList.add('hidden');
        }
        return;
      }

      const tag = (e.target.tagName || '').toLowerCase();
      const editing = tag === 'input' || tag === 'textarea';

      if (activeDetailId && el.imageLightbox.classList.contains('hidden')) {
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
        const prev = await store.undo();
        if (prev) {
          state = prev;
          el.undoBar.classList.add('hidden');
          render();
        }
      }
    });
  }

  async function init() {
    state = await store.getState();
    updateClock();
    setInterval(() => {
      updateClock();
      if (!activeDetailId) render();
    }, 30000);
    bindEvents();
    render();
  }

  init();
})();
