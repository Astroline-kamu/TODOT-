/**
 * TODOT 到期全屏提醒（画面全在 alert.css，这里只管内容和按钮）
 */
(function () {
  'use strict';

  const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
  const $ = (id) => document.getElementById(id);

  const el = {
    stage: $('alertStage'),
    kicker: $('alertKicker'),
    overdueTimer: $('alertOverdueTimer'),
    title: $('alertTaskTitle'),
    dueChip: $('alertDueChip'),
    priorityChip: $('alertPriorityChip'),
    notes: $('alertTaskNotes'),
    queueBlock: $('alertQueueBlock'),
    queueList: $('alertQueueList'),
    btnComplete: $('btnAlertComplete'),
    btnSnooze: $('btnAlertSnooze'),
    btnOpen: $('btnAlertOpen'),
    btnDismiss: $('btnAlertDismiss')
  };

  let payload = null;
  let activeIndex = 0;
  let closing = false;
  let tickTimer = null;
  let loadSeq = 0;
  let lastChimeAt = 0;
  let dismissFallbackTimer = null;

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

  function parseLocalDateTime(str) {
    if (!str || !str.includes('T')) return null;
    const [d, t] = str.split('T');
    const [y, mo, da] = d.split('-').map(Number);
    const [h, mi] = t.split(':').map(Number);
    if (!y || !mo || !da) return null;
    return new Date(y, mo - 1, da, h || 0, mi || 0, 0, 0);
  }

  function formatDueShort(str) {
    const dt = parseLocalDateTime(str);
    if (!dt) return str || '--:--';
    const now = new Date();
    const sameDay =
      dt.getFullYear() === now.getFullYear() &&
      dt.getMonth() === now.getMonth() &&
      dt.getDate() === now.getDate();
    const hm = `${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
    if (sameDay) return `今天 ${hm}`;
    return `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())} ${hm}`;
  }

  function formatOverdueDuration(dueStr) {
    const dt = parseLocalDateTime(dueStr);
    if (!dt) return '到点了';
    const diffSec = Math.max(0, Math.floor((Date.now() - dt.getTime()) / 1000));
    const h = Math.floor(diffSec / 3600);
    const m = Math.floor((diffSec % 3600) / 60);
    const s = diffSec % 60;
    if (h > 0) return `已经过了 ${pad2(h)}:${pad2(m)}:${pad2(s)}`;
    return `已经过了 ${pad2(m)}:${pad2(s)}`;
  }

  /** 克制的双音提示（Web Audio 合成，无需外部音频文件） */
  function playChime() {
    try {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) return;
      const ctx = new AudioCtx();
      const now = ctx.currentTime;

      const pulses = [
        { freq: 659.25, start: 0.0, dur: 0.16, peak: 0.065 },
        { freq: 523.25, start: 0.19, dur: 0.24, peak: 0.055 }
      ];

      pulses.forEach((p) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'triangle';
        osc.frequency.setValueAtTime(p.freq, now + p.start);

        gain.gain.setValueAtTime(0.0001, now + p.start);
        gain.gain.exponentialRampToValueAtTime(p.peak, now + p.start + 0.025);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + p.start + p.dur);

        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now + p.start);
        osc.stop(now + p.start + p.dur + 0.02);
      });

      setTimeout(() => {
        ctx.close().catch(() => {});
      }, 900);
    } catch (_e) {}
  }

  function currentItem() {
    if (!payload || !Array.isArray(payload.items) || payload.items.length === 0) return null;
    if (activeIndex >= payload.items.length) activeIndex = 0;
    return payload.items[activeIndex];
  }

  function updateClocks() {
    const item = currentItem();
    if (item) {
      el.overdueTimer.textContent = payload.preview ? '只是试一下' : formatOverdueDuration(item.dueAt);
    }
  }

  function render() {
    const item = currentItem();
    if (!item) return;

    const total = payload.items.length;
    el.kicker.textContent = total > 1 ? `有 ${total} 件到点了，还没做完` : '到点了，还没做完';

    el.title.textContent = item.text || '没写标题';
    el.dueChip.textContent = `截止 ${formatDueShort(item.dueAt)}`;
    el.priorityChip.classList.toggle('hidden', !item.important);

    const notes = (item.notes || '').trim();
    el.notes.textContent = notes;
    el.notes.classList.toggle('hidden', !notes);

    if (total > 1) {
      el.queueBlock.classList.remove('hidden');
      el.queueList.innerHTML = payload.items
        .map(
          (it, idx) => `
          <button type="button" class="queue-item-btn ${idx === activeIndex ? 'active' : ''}" data-qidx="${idx}">
            <span class="queue-item-title">${escapeHtml(it.text)}</span>
            <span class="queue-item-due">${escapeHtml(formatDueShort(it.dueAt))}</span>
          </button>
        `
        )
        .join('');
    } else {
      el.queueBlock.classList.add('hidden');
      el.queueList.innerHTML = '';
    }

    updateClocks();
  }

  function startClock() {
    if (!tickTimer) {
      tickTimer = setInterval(updateClocks, 1000);
    }
  }

  function stopClock() {
    if (tickTimer) {
      clearInterval(tickTimer);
      tickTimer = null;
    }
  }

  function enterDormant() {
    if (dismissFallbackTimer) {
      clearTimeout(dismissFallbackTimer);
      dismissFallbackTimer = null;
    }
    stopClock();
    closing = false;
    el.stage.classList.remove('is-leaving');
    el.stage.classList.add('is-dormant');
  }

  function smoothDismiss(fn) {
    if (closing) return;
    closing = true;
    el.stage.classList.add('is-leaving');
    if (dismissFallbackTimer) clearTimeout(dismissFallbackTimer);
    // 兜底保护：若意外未能隐藏，1.5s 后释放关闭锁，绝不让按钮永久失效
    dismissFallbackTimer = setTimeout(() => {
      dismissFallbackTimer = null;
      if (!el.stage.classList.contains('is-dormant')) {
        closing = false;
        el.stage.classList.remove('is-leaving');
      }
    }, 1500);
    setTimeout(() => {
      Promise.resolve()
        .then(() => fn())
        .catch(() => invoke('dismiss_alert_overlay').catch(() => {}));
    }, 160);
  }

  async function loadAndShow() {
    const seq = ++loadSeq;
    if (dismissFallbackTimer) {
      clearTimeout(dismissFallbackTimer);
      dismissFallbackTimer = null;
    }
    closing = false;
    el.stage.classList.remove('is-leaving');
    // 复用隐藏窗口时先切入 dormant 再强制回流，让四边水墨与纸条进场动画每次都能干净重播
    el.stage.classList.add('is-dormant');
    void el.stage.offsetWidth;
    el.stage.classList.remove('is-dormant');
    try {
      const [next, st] = await Promise.all([invoke('get_alert_payload'), invoke('get_state').catch(() => null)]);
      if (seq !== loadSeq) return;
      document.documentElement.dataset.theme = st?.settings?.theme === 'graphite' ? 'graphite' : 'ceramic';
      if (!next || !next.items || next.items.length === 0) {
        enterDormant();
        await invoke('dismiss_alert_overlay').catch(() => {});
        return;
      }
      payload = next;
      activeIndex = 0;
      render();
      startClock();
      try {
        window.focus();
        el.stage.tabIndex = -1;
        el.stage.focus({ preventScroll: true });
      } catch (_e) {}
      const now = Date.now();
      if (payload.sound && now - lastChimeAt > 600) {
        lastChimeAt = now;
        playChime();
      }
    } catch (_e) {
      if (seq === loadSeq) {
        enterDormant();
        invoke('dismiss_alert_overlay').catch(() => {});
      }
    }
  }

  window.__todotShowAlert = loadAndShow;
  window.__todotAlertDormant = enterDormant;

  el.queueList.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-qidx]');
    if (!btn) return;
    activeIndex = Number(btn.dataset.qidx) || 0;
    render();
  });

  el.btnComplete.addEventListener('click', async () => {
    const item = currentItem();
    if (!item || closing) return;
    if (payload.preview) {
      smoothDismiss(() => invoke('dismiss_alert_overlay'));
      return;
    }
    try {
      const rest = await invoke('alert_complete_item', { id: item.id });
      if (rest && rest.items && rest.items.length > 0) {
        payload = rest;
        activeIndex = 0;
        render();
      } else {
        closing = true;
        el.stage.classList.add('is-leaving');
      }
    } catch (_e) {
      smoothDismiss(() => invoke('dismiss_alert_overlay'));
    }
  });

  el.btnSnooze.addEventListener('click', async () => {
    const item = currentItem();
    if (!item || closing) return;
    if (payload.preview) {
      smoothDismiss(() => invoke('dismiss_alert_overlay'));
      return;
    }
    try {
      const rest = await invoke('alert_snooze_item', { id: item.id, minutes: 15 });
      if (rest && rest.items && rest.items.length > 0) {
        payload = rest;
        activeIndex = 0;
        render();
      } else {
        closing = true;
        el.stage.classList.add('is-leaving');
      }
    } catch (_e) {
      smoothDismiss(() => invoke('dismiss_alert_overlay'));
    }
  });

  el.btnOpen.addEventListener('click', () => {
    const item = currentItem();
    if (!item || closing) return;
    smoothDismiss(() => invoke('alert_open_item', { id: item.id }));
  });

  el.btnDismiss.addEventListener('click', () => {
    smoothDismiss(() => invoke('dismiss_alert_overlay'));
  });

  el.stage.addEventListener('click', (e) => {
    if (e.target === el.stage) {
      smoothDismiss(() => invoke('dismiss_alert_overlay'));
    }
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      smoothDismiss(() => invoke('dismiss_alert_overlay'));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      el.btnComplete.click();
    }
  });

  window.addEventListener('beforeunload', () => {
    stopClock();
  });

  loadAndShow();
})();
