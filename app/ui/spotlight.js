/**
 * TODOT 类 macOS Spotlight 屏幕中心快速输入弹窗控制器
 * 实时草稿持久化（文本 + 时间 + 重点 + 剪贴板图片/文件），点空白消失与关闭软件均不丢失。
 */
(function () {
  'use strict';

  const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
  const $ = (id) => document.getElementById(id);

  const el = {
    shell: $('spotShell'),
    dayFill: $('spotDayFill'),
    dayTip: $('spotDayTip'),
    form: $('spotForm'),
    input: $('spotInput'),
    sum: $('spotSum'),
    draftTag: $('spotDraftTag'),
    footer: $('spotFooter'),
    pickerDrawer: $('spotPickerDrawer'),
    parseRow: $('spotParseRow'),
    attachRow: $('spotAttachRow'),
    attachList: $('spotAttachList'),
    dueReadout: $('spotDueReadout'),
    timeChips: $('spotTimeChips'),
    btnImportant: $('btnSpotImportant'),
    btnClear: $('btnSpotClear'),
    btnSubmit: $('btnSpotSubmit')
  };

  const quick = new window.TodotQuickParse.QuickParseSession();
  let draftImportant = false;
  let draftAttachments = [];
  let pickerOpen = false;
  let spotTimePicker = null;
  let saveTimer = null;
  let submitting = false;
  let sumHit = null;
  let sumTimer = null;

  function pad2(n) {
    return String(n).padStart(2, '0');
  }

  function escapeHtml(str) {
    return String(str || '').replace(/[&<>"']/g, (m) => ({
      '&': '&amp;',
      '<': '&lt;',
      '>': '&gt;',
      '"': '&quot;',
      "'": '&#39;'
    }[m]));
  }

  function toLocalInputValue(date) {
    return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}T${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  }

  function defaultDueValue() {
    const d = new Date();
    const passed = d.getHours() > 17 || (d.getHours() === 17 && d.getMinutes() >= 30);
    if (passed) d.setDate(d.getDate() + 1);
    d.setHours(17, 30, 0, 0);
    return toLocalInputValue(d);
  }

  function resolvePreset(key) {
    if (key === '1200') {
      const d = new Date();
      d.setHours(12, 0, 0, 0);
      return toLocalInputValue(d);
    }
    return defaultDueValue();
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

  function formatDueReadout(str) {
    if (!str || !str.includes('T')) return '今天 17:30';
    const [dp, tp] = str.split('T');
    const [y, m, d] = dp.split('-').map(Number);
    const now = new Date();
    const t0 = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const t1 = new Date(y, m - 1, d).getTime();
    const diff = Math.round((t1 - t0) / 86400000);
    if (diff === 0) return `今天 ${tp}`;
    if (diff === 1) return `明天 ${tp}`;
    if (diff === 2) return `后天 ${tp}`;
    return `${pad2(m)}.${pad2(d)} ${tp}`;
  }

  function updateDayBar() {
    const now = new Date();
    const frac = (now.getHours() * 60 + now.getMinutes() + now.getSeconds() / 60) / 1440;
    const pct = `${(frac * 100).toFixed(2)}%`;
    el.dayFill.style.setProperty('--day-pct', pct);
    el.dayTip.style.setProperty('--day-pct', pct);
  }

  function getExtLabel(name) {
    const m = String(name || '').match(/\.([a-zA-Z0-9]{1,6})$/);
    return m ? m[1].toUpperCase() : 'FILE';
  }

  function syncHeight() {
    el.input.style.height = 'auto';
    const nextInputH = Math.min(230, Math.max(26, el.input.scrollHeight));
    el.input.style.height = `${nextInputH}px`;

    requestAnimationFrame(() => {
      const parseH = el.parseRow.classList.contains('hidden') ? 0 : el.parseRow.offsetHeight;
      const attH = el.attachRow.classList.contains('hidden') ? 0 : el.attachRow.offsetHeight;
      const pickH = el.pickerDrawer.classList.contains('hidden') ? 0 : el.pickerDrawer.offsetHeight;
      const footH = el.footer ? el.footer.offsetHeight : 44;
      // 7px 今日一笔 + 24px 输入区上下内边距 + 输入高度 + 识别标签 + 附件区 + 展开选择器 + 底栏 + 4px 边框余量
      const needed = Math.ceil(7 + 24 + nextInputH + parseH + attH + pickH + footH + 4);
      invoke('resize_spotlight', { height: needed }).catch(() => {});
    });
  }

  function renderParseChips() {
    const chips = quick.chips;
    el.parseRow.classList.toggle('hidden', chips.length === 0);
    el.parseRow.innerHTML = chips
      .map(
        (c) => `
        <span class="spot-parse-chip ${c.kind === 'important' ? 'is-important' : ''}" title="识别自「${escapeHtml(c.raw.trim())}」">
          ${escapeHtml(c.label)}
          <button type="button" class="spot-parse-rm" data-parse-rm="${escapeHtml(c.key)}" title="不识别，还回标题" aria-label="不识别「${escapeHtml(c.raw.trim())}」">×</button>
        </span>
      `
      )
      .join('');
  }

  /** 答案写在算式头顶；算式折到第二行去了，就靠右边放 */
  function placeSum() {
    const css = getComputedStyle(el.input);
    const pen = document.createElement('canvas').getContext('2d');
    pen.font = `${css.fontWeight} ${css.fontSize} ${css.fontFamily}`;
    const text = el.input.value;
    const room = el.input.clientWidth - parseFloat(css.paddingRight);
    const fits = pen.measureText(text.slice(0, sumHit.end)).width <= room;
    const x = fits ? pen.measureText(text.slice(0, sumHit.start)).width : room;
    el.sum.style.left = `${el.input.offsetLeft + Math.max(0, Math.min(x, room - el.sum.offsetWidth))}px`;
  }

  /** 彩蛋：写了算式，停手片刻浮出答案。算式一变先收走，不留一个过时的数在上面 */
  function renderSum() {
    const last = sumHit;
    sumHit = window.TodotQuickMath.find(el.input.value);
    if (sumHit && last && sumHit.label === last.label) {
      if (el.sum.classList.contains('is-out')) placeSum();
      return;
    }
    clearTimeout(sumTimer);
    el.sum.classList.remove('is-out');
    if (!sumHit) return;
    sumTimer = setTimeout(() => {
      el.sum.textContent = sumHit.label;
      placeSum();
      el.sum.classList.add('is-out');
    }, 450);
  }

  function renderDraftUI() {
    const hasContent = Boolean(el.input.value.trim()) || draftAttachments.length > 0;
    el.draftTag.classList.toggle('hidden', !hasContent);
    el.btnClear.classList.toggle('hidden', !hasContent);

    quick.setText(el.input.value);
    const draftDueAt = quick.dueAt;
    renderParseChips();
    renderSum();
    el.dueReadout.textContent = `${formatDueReadout(draftDueAt)} ${pickerOpen ? '▴' : '▾'}`;
    el.dueReadout.classList.toggle('is-open', pickerOpen);
    el.pickerDrawer.classList.toggle('hidden', !pickerOpen);
    if (spotTimePicker) {
      spotTimePicker.setValue(draftDueAt);
    }

    const p12 = resolvePreset('1200');
    const p1730 = resolvePreset('1730');
    el.timeChips.querySelectorAll('[data-spreset]').forEach((btn) => {
      const k = btn.dataset.spreset;
      btn.classList.toggle('active', (k === '1200' && draftDueAt === p12) || (k === '1730' && draftDueAt === p1730));
    });

    el.btnImportant.classList.toggle('active', draftImportant || quick.important);

    const hasAtt = draftAttachments.length > 0;
    el.attachRow.classList.toggle('hidden', !hasAtt);
    if (hasAtt) {
      el.attachList.innerHTML = draftAttachments
        .map(
          (a) => `
        <span class="spot-att-chip" title="${escapeHtml(a.name)}">
          ${a.kind === 'image' && a.previewDataUrl
            ? `<img class="spot-att-thumb" src="${a.previewDataUrl}" data-view-att="${a.id}" title="看大图" alt="" />`
            : `<span class="spot-att-ext">${escapeHtml(getExtLabel(a.name))}</span>`}
          <span class="spot-att-name">${escapeHtml(a.name)}</span>
          <button type="button" class="spot-att-rm" data-rm-att="${a.id}" title="移除">×</button>
        </span>
      `
        )
        .join('');
    } else {
      el.attachList.innerHTML = '';
    }

    syncHeight();
  }

  async function persistDraftNow() {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    if (submitting) return;
    try {
      await invoke('save_quick_draft', {
        text: el.input.value || '',
        dueAt: quick.dueAt,
        important: Boolean(draftImportant),
        ignored: quick.ignored
      });
    } catch (_e) {}
  }

  function scheduleDraftSave() {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      saveTimer = null;
      persistDraftNow();
    }, 140);
  }

  async function loadDraftAndFocus(theme) {
    if (theme) {
      document.documentElement.setAttribute('data-theme', theme === 'ceramic' ? 'ceramic' : 'graphite');
    } else {
      try {
        const st = await invoke('get_state');
        if (st && st.settings) {
          document.documentElement.setAttribute('data-theme', st.settings.theme === 'ceramic' ? 'ceramic' : 'graphite');
        }
      } catch (_e) {}
    }

    updateDayBar();
    el.shell.classList.remove('is-opening');
    void el.shell.offsetWidth; // 重排一次，动画才会从头再放
    el.shell.classList.add('is-opening');
    try {
      const d = await invoke('get_quick_draft');
      if (d) {
        el.input.value = d.text || '';
        draftAttachments = Array.isArray(d.attachments) ? d.attachments : [];
        const hasDraftContent = Boolean((d.text || '').trim()) || draftAttachments.length > 0;
        quick.load(hasDraftContent ? d : {});
        draftImportant = Boolean(d.important);
      }
    } catch (_e) {}

    pickerOpen = false;
    if (spotTimePicker) spotTimePicker.closeCalendar();
    renderDraftUI();
    requestAnimationFrame(() => {
      el.input.focus();
      const len = el.input.value.length;
      el.input.setSelectionRange(len, len);
    });
  }

  window.__todotSpotlightOpen = (theme) => loadDraftAndFocus(theme);
  window.__todotSpotlightTheme = (theme) => {
    document.documentElement.setAttribute('data-theme', theme === 'ceramic' ? 'ceramic' : 'graphite');
  };

  function readFileAsDataUrl(file) {
    return new Promise((resolve, reject) => {
      const r = new FileReader();
      r.onload = () => resolve(String(r.result || ''));
      r.onerror = () => reject(new Error('读取文件失败'));
      r.readAsDataURL(file);
    });
  }

  async function stageBrowserFiles(fileList) {
    const files = Array.from(fileList || []);
    if (!files.length) return;
    const payloads = [];
    for (const f of files) {
      const isImg = (f.type || '').startsWith('image/') || /\.(png|jpe?g|webp|gif|bmp|svg)$/i.test(f.name || '');
      const dataUrl = await readFileAsDataUrl(f);
      payloads.push({
        kind: isImg ? 'image' : 'file',
        name: f.name || (isImg ? `截图-${Date.now()}.png` : `file-${Date.now()}`),
        mime: f.type || '',
        sourcePath: null,
        dataUrl
      });
    }
    try {
      const updated = await invoke('add_quick_draft_attachments', { attachments: payloads });
      if (updated) {
        draftAttachments = updated.attachments || [];
        renderDraftUI();
      }
    } catch (_e) {}
  }

  async function stageNativeItems(items) {
    const payloads = items.map((att) => ({
      kind: att.kind,
      name: att.name,
      mime: att.mime || '',
      sourcePath: att.sourcePath || null,
      dataUrl: att.sourcePath ? null : (att.dataUrl || null)
    }));
    try {
      const updated = await invoke('add_quick_draft_attachments', { attachments: payloads });
      if (updated) {
        draftAttachments = updated.attachments || [];
        renderDraftUI();
      }
    } catch (_e) {}
  }

  el.input.addEventListener('input', () => {
    renderDraftUI();
    scheduleDraftSave();
  });

  el.input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      el.form.requestSubmit();
    }
  });

  el.form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (submitting) return;
    quick.setText(el.input.value);
    const { title, notes, recurrence } = quick;
    if (!title && draftAttachments.length === 0) return;

    submitting = true;
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }

    // 保存快照后立即清空界面并阻断 blur 回写，避免隐藏弹窗触发 blur 把刚提交的内容又存回草稿
    const prevRaw = el.input.value;
    const prevQuick = quick.snapshot();
    const prevImp = draftImportant;
    const prevAtts = draftAttachments;
    const commitDue = quick.dueAt;
    const commitImp = draftImportant || quick.important;

    el.input.value = '';
    quick.reset();
    draftImportant = false;
    draftAttachments = [];
    pickerOpen = false;
    if (spotTimePicker) spotTimePicker.closeCalendar();
    renderDraftUI();

    try {
      await invoke('commit_quick_draft', {
        text: title,
        notes,
        dueAt: commitDue,
        important: commitImp,
        recurrence
      });
    } catch (_err) {
      el.input.value = prevRaw;
      quick.restore(prevQuick);
      draftImportant = prevImp;
      draftAttachments = prevAtts;
      renderDraftUI();
    } finally {
      submitting = false;
    }
  });

  spotTimePicker = new window.TodotTimePicker(el.pickerDrawer, {
    value: defaultDueValue(),
    compact: true,
    onChange: (nextVal) => {
      quick.setManualDue(nextVal);
      renderDraftUI();
      persistDraftNow();
    },
    onLayout: () => syncHeight()
  });

  el.dueReadout.addEventListener('click', () => {
    pickerOpen = !pickerOpen;
    if (!pickerOpen && spotTimePicker) spotTimePicker.closeCalendar();
    renderDraftUI();
  });

  el.timeChips.addEventListener('click', (e) => {
    const pBtn = e.target.closest('[data-spreset]');
    if (pBtn) {
      quick.setManualDue(resolvePreset(pBtn.dataset.spreset));
      renderDraftUI();
      persistDraftNow();
      el.input.focus();
      return;
    }
    const rBtn = e.target.closest('[data-srel]');
    if (rBtn) {
      const d = new Date(Date.now() + Number(rBtn.dataset.srel) * 60 * 1000);
      d.setSeconds(0, 0);
      quick.setManualDue(toLocalInputValue(d));
      renderDraftUI();
      persistDraftNow();
      el.input.focus();
      return;
    }
    const sBtn = e.target.closest('[data-sstep]');
    if (sBtn) {
      quick.setManualDue(shiftLocalDateTime(quick.dueAt, Number(sBtn.dataset.sstep)));
      renderDraftUI();
      persistDraftNow();
      el.input.focus();
    }
  });

  // 点 × 或 ● 时焦点留在输入框，不打断接着打字
  el.parseRow.addEventListener('mousedown', (e) => e.preventDefault());
  el.parseRow.addEventListener('click', (e) => {
    const rm = e.target.closest('[data-parse-rm]');
    if (!rm) return;
    quick.reject(rm.dataset.parseRm);
    renderDraftUI();
    persistDraftNow();
    el.input.focus();
  });

  el.btnImportant.addEventListener('click', () => {
    const turnOff = draftImportant || quick.important;
    if (turnOff) quick.chips.filter((c) => c.kind === 'important').forEach((c) => quick.reject(c.key));
    draftImportant = !turnOff;
    renderDraftUI();
    persistDraftNow();
    el.input.focus();
  });

  el.btnClear.addEventListener('click', async () => {
    el.input.value = '';
    quick.reset();
    draftImportant = false;
    try {
      await invoke('clear_quick_draft');
      draftAttachments = [];
    } catch (_e) {}
    renderDraftUI();
    el.input.focus();
  });

  async function removeAttachment(id) {
    try {
      const updated = await invoke('remove_quick_draft_attachment', { id });
      if (updated) {
        draftAttachments = updated.attachments || [];
        renderDraftUI();
      }
    } catch (_e) {}
    el.input.focus();
  }

  el.attachList.addEventListener('click', (e) => {
    const rm = e.target.closest('[data-rm-att]');
    if (rm) {
      removeAttachment(rm.dataset.rmAtt);
      return;
    }
    const att = draftAttachments.find((a) => a.id === e.target.dataset.viewAtt);
    if (!att) return;
    window.__todotViewerRemove = () => removeAttachment(att.id);
    invoke('open_image_viewer', { image: { name: att.name, mime: att.mime, dataUrl: att.previewDataUrl, removable: true } }).catch(() => {});
  });

  // 支持粘贴剪贴板图片、文件或纯文本
  document.addEventListener('paste', async (e) => {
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

    if (dtFiles.length === 0 && !hasFilesType && plainText) {
      return;
    }

    e.preventDefault();
    let nativeItems = [];
    try {
      nativeItems = (await invoke('read_clipboard_attachments')) || [];
    } catch (_e) {}

    const preferNative =
      nativeItems.length > 0 &&
      (nativeItems.some((it) => Boolean(it.sourcePath)) ||
        nativeItems.some((it) => it.mime === 'image/png') ||
        dtFiles.length === 0);

    if (preferNative) {
      await stageNativeItems(nativeItems);
    } else if (dtFiles.length > 0) {
      await stageBrowserFiles(dtFiles);
    } else if (nativeItems.length > 0) {
      await stageNativeItems(nativeItems);
    } else if (plainText) {
      document.execCommand('insertText', false, plainText);
    }
  });

  el.shell.addEventListener('dragover', (e) => {
    e.preventDefault();
    el.shell.classList.add('drag-hover');
  });
  el.shell.addEventListener('dragleave', () => {
    el.shell.classList.remove('drag-hover');
  });
  el.shell.addEventListener('drop', async (e) => {
    e.preventDefault();
    el.shell.classList.remove('drag-hover');
    await stageBrowserFiles(e.dataTransfer?.files);
  });

  document.addEventListener('keydown', async (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      if (pickerOpen) {
        pickerOpen = false;
        if (spotTimePicker) spotTimePicker.closeCalendar();
        renderDraftUI();
        el.input.focus();
        return;
      }
      await persistDraftNow();
      invoke('hide_spotlight', { restoreFocus: true }).catch(() => {});
    }
  });

  window.addEventListener('blur', () => {
    if (!submitting) {
      persistDraftNow();
    }
  });

  loadDraftAndFocus();
})();
