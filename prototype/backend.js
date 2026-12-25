/**
 * 清序 // 朴素科幻桌面小清单 — 本地数据层 (Mock Rust Storage)
 * 支持：条目时间（创建时间 + 计划时间）、明细文本、图片附件（含压缩存储与撤销）。
 */

(function (global) {
  'use strict';

  const STORAGE_KEY = 'cleardo_minimal_scifi_v7';

  function uid(prefix = 't') {
    return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
  }

  function clone(obj) {
    return JSON.parse(JSON.stringify(obj));
  }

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

  function defaultDueValue() {
    return offsetDate(0, 17, 30, 0);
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
    dt.setTime(dt.getTime() + deltaMinutes * 60 * 1000);
    return toLocalInputValue(dt);
  }
  // 一张极轻量内联矢量示意缩略图，方便用户点开首条任务即可直观预览图片附件效果
  function createDemoBlueprintSvg() {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="480" height="300" viewBox="0 0 480 300">
      <rect width="480" height="300" fill="#14181d"/>
      <g stroke="#2a3440" stroke-width="1">
        <line x1="0" y1="60" x2="480" y2="60"/><line x1="0" y1="120" x2="480" y2="120"/>
        <line x1="0" y1="180" x2="480" y2="180"/><line x1="0" y1="240" x2="480" y2="240"/>
        <line x1="80" y1="0" x2="80" y2="300"/><line x1="160" y1="0" x2="160" y2="300"/>
        <line x1="240" y1="0" x2="240" y2="300"/><line x1="320" y1="0" x2="320" y2="300"/>
        <line x1="400" y1="0" x2="400" y2="300"/>
      </g>
      <rect x="44" y="38" width="168" height="224" rx="4" fill="#1a1f26" stroke="#8ab4c8" stroke-width="1.5"/>
      <line x1="44" y1="68" x2="212" y2="68" stroke="#8ab4c8" stroke-opacity="0.45"/>
      <rect x="58" y="84" width="140" height="22" rx="2" fill="#111418" stroke="#485664"/>
      <rect x="58" y="120" width="140" height="28" rx="2" fill="#232931" stroke="#d98245" stroke-opacity="0.7"/>
      <rect x="58" y="156" width="140" height="28" rx="2" fill="#20262e"/>
      <rect x="58" y="192" width="140" height="28" rx="2" fill="#20262e"/>
      <g fill="#8ab4c8" font-family="Consolas,monospace" font-size="12">
        <text x="244" y="76">SPEC // 340 x 580</text>
        <text x="244" y="106" fill="#9ea7b2">• ALWAYS ON DESKTOP</text>
        <text x="244" y="130" fill="#9ea7b2">• TIMESTAMP PER ITEM</text>
        <text x="244" y="154" fill="#9ea7b2">• NOTES &amp; IMAGE ATTACH</text>
        <text x="244" y="178" fill="#d98245">• RUST + SQLITE READY</text>
      </g>
      <path d="M212 134 L238 134" stroke="#d98245" stroke-dasharray="3 3"/>
    </svg>`;
    return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
  }

  function datePart(dtStr) {
    return dtStr && dtStr.length >= 10 ? dtStr.slice(0, 10) : '';
  }

  function buildDailyLogs(items) {
    const today = toLocalInputValue(new Date()).slice(0, 10);
    const nowStr = toLocalInputValue(new Date());
    const dateSet = new Set([today]);
    items.forEach((it) => {
      if (it.createdDate) dateSet.add(it.createdDate);
      if (it.completedDate) dateSet.add(it.completedDate);
    });
    const dates = Array.from(dateSet).sort().reverse();
    return dates.map((d) => ({
      date: d,
      createdCount: items.filter((it) => it.createdDate === d).length,
      completedCount: items.filter((it) => it.done && it.completedDate === d).length,
      carryoverCount: items.filter((it) => it.createdDate && it.createdDate < d && (!it.done || it.completedDate >= d)).length,
      overdueCount: items.filter((it) => it.createdDate && it.createdDate <= d && (!it.done || it.completedDate > d) && it.dueAt && (d === today ? it.dueAt < nowStr : datePart(it.dueAt) < d)).length,
      pendingCount: items.filter((it) => it.createdDate && it.createdDate <= d && (!it.done || it.completedDate > d)).length,
      updatedAt: nowStr
    }));
  }

  function createInitialState() {
    const nowStr = toLocalInputValue(new Date());
    const today = datePart(nowStr);
    const d1Create = offsetDate(0, 10, 15, -1);
    const d1Due = offsetDate(0, 17, 30, -1);
    const d1Done = offsetDate(0, 16, 40, -1);
    const d2Create = offsetDate(0, 14, 20, -2);
    const d2Due = offsetDate(0, 17, 30, -1);

    const items = [
      {
        id: 'demo_carry',
        text: '历史遗留：补全接口压测报告并归档',
        notes: '前天创建、尚未完成的任务会自动置顶展示在「遗留未完成」区块，直到勾选完成。',
        dueAt: d2Due,
        createdAt: d2Create,
        createdDate: datePart(d2Create),
        completedAt: '',
        completedDate: '',
        images: [
          {
            id: 'img_demo_1',
            name: 'layout-spec.svg',
            dataUrl: createDemoBlueprintSvg(),
            addedAt: d2Create
          }
        ],
        done: false,
        important: true,
        order: 0
      },
      {
        id: 'demo_2',
        text: '整理下午同步会议纪要并发送邮件',
        notes: '每条待办都记录创建时间、预计截止时间、完成时间，默认截止今天 17:30。',
        dueAt: defaultDueValue(),
        createdAt: nowStr,
        createdDate: today,
        completedAt: '',
        completedDate: '',
        images: [],
        done: false,
        important: false,
        order: 1
      },
      {
        id: 'demo_3',
        text: '顺路买牛奶和咖啡豆',
        notes: '',
        dueAt: defaultDueValue(),
        createdAt: nowStr,
        createdDate: today,
        completedAt: '',
        completedDate: '',
        images: [],
        done: false,
        important: false,
        order: 2
      },
      {
        id: 'demo_4',
        text: '昨日已完成：核对本地 SQLite 存储方案',
        notes: '可在底部「历史」页按天查看每天的数据留存。',
        dueAt: d1Due,
        createdAt: d1Create,
        createdDate: datePart(d1Create),
        completedAt: d1Done,
        completedDate: datePart(d1Done),
        images: [],
        done: true,
        important: false,
        order: 3
      }
    ];

    return {
      items,
      dailyLogs: buildDailyLogs(items),
      settings: {
        theme: 'graphite',
        alwaysOnTop: true,
        translucent: false,
        shaded: false,
        doneCollapsed: false,
        dbDir: navigator.platform && /mac/i.test(navigator.platform) ? '~/Documents/TODOT' : 'D:\\TODOT'
      }
    };
  }

  function normalizeItem(it) {
    const nowStr = toLocalInputValue(new Date());
    const createdAt = typeof it.createdAt === 'string' && it.createdAt ? it.createdAt : nowStr;
    const done = Boolean(it.done);
    const completedAt = done ? (it.completedAt || createdAt) : '';
    return {
      id: it.id || uid('t'),
      text: String(it.text || '未命名待办'),
      notes: String(it.notes || ''),
      dueAt: typeof it.dueAt === 'string' ? it.dueAt : '',
      createdAt,
      createdDate: it.createdDate || datePart(createdAt),
      completedAt,
      completedDate: done ? (it.completedDate || datePart(completedAt)) : '',
      images: Array.isArray(it.images) ? it.images : [],
      done,
      important: Boolean(it.important),
      order: Number.isFinite(it.order) ? it.order : 0
    };
  }

  class LiteTodoStore {
    constructor() {
      this._state = this._load();
      this._lastSnapshot = null;
    }

    _load() {
      try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (!raw) {
          const init = createInitialState();
          this._save(init);
          return init;
        }
        const parsed = JSON.parse(raw);
        if (!parsed || !Array.isArray(parsed.items)) throw new Error('invalid');
        parsed.items = parsed.items.map(normalizeItem);
        parsed.settings = Object.assign(createInitialState().settings, parsed.settings || {});
        if (parsed.settings.theme !== 'graphite' && parsed.settings.theme !== 'ceramic') {
          parsed.settings.theme = 'graphite';
        }
        return parsed;
      } catch (_e) {
        const init = createInitialState();
        this._save(init);
        return init;
      }
    }

    _save(data) {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
        return true;
      } catch (_e) {
        return false;
      }
    }

    _remember() {
      this._lastSnapshot = clone(this._state);
    }

    _commit() {
      this._state.dailyLogs = buildDailyLogs(this._state.items);
      const ok = this._save(this._state);
      if (!ok && this._lastSnapshot) {
        this._state = this._lastSnapshot;
        this._lastSnapshot = null;
        throw new Error('本地浏览器存储空间已满（迁移 Rust 本地磁盘后无此限制）');
      }
      return clone(this._state);
    }

    async getState() {
      this._state.dailyLogs = buildDailyLogs(this._state.items);
      return clone(this._state);
    }

    async getStorageInfo() {
      const isMac = navigator.platform && /mac/i.test(navigator.platform);
      const defaultDir = isMac ? '~/Documents/TODOT' : 'D:\\TODOT';
      const dbDir = this._state.settings.dbDir || defaultDir;
      const sep = isMac ? '/' : '\\';
      return {
        dbDir,
        dbFile: `${dbDir.replace(/[\\/]+$/, '')}${sep}todot.db`,
        defaultDir,
        isDefault: dbDir.toLowerCase() === defaultDir.toLowerCase(),
        dbSizeBytes: JSON.stringify(this._state).length,
        imageCount: this._state.items.reduce((a, b) => a + (b.images ? b.images.length : 0), 0),
        platform: isMac ? 'macOS' : 'Windows'
      };
    }

    async setDataDir(dir) {
      this._state.settings.dbDir = String(dir || '').trim();
      const state = this._commit();
      return { state, storage: await this.getStorageInfo(), mode: 'migrated' };
    }

    async resetDataDir() {
      const isMac = navigator.platform && /mac/i.test(navigator.platform);
      this._state.settings.dbDir = isMac ? '~/Documents/TODOT' : 'D:\\TODOT';
      const state = this._commit();
      return { state, storage: await this.getStorageInfo(), mode: 'migrated' };
    }

    async pickDataDir() {
      return null;
    }

    async openDataDir() {}

    async undo() {
      if (!this._lastSnapshot) return null;
      this._state = this._lastSnapshot;
      this._lastSnapshot = null;
      this._save(this._state);
      return clone(this._state);
    }

    async add({ text, dueAt = '' }) {
      const clean = String(text || '').trim();
      if (!clean) return this.getState();
      this._remember();
      const minOrder = this._state.items.reduce((m, it) => Math.min(m, it.order ?? 0), 0);
      const nowStr = toLocalInputValue(new Date());
      this._state.items.unshift({
        id: uid('t'),
        text: clean,
        notes: '',
        dueAt: dueAt || defaultDueValue(),
        createdAt: nowStr,
        createdDate: datePart(nowStr),
        completedAt: '',
        completedDate: '',
        images: [],
        done: false,
        important: false,
        order: minOrder - 1
      });
      return this._commit();
    }

    async update(id, patch, recordUndo = false) {
      const it = this._state.items.find((x) => x.id === id);
      if (!it) return this.getState();
      if (recordUndo) this._remember();
      Object.assign(it, patch);
      return this._commit();
    }

    async toggleDone(id) {
      const it = this._state.items.find((x) => x.id === id);
      if (!it) return this.getState();
      this._remember();
      it.done = !it.done;
      if (it.done) {
        const nowStr = toLocalInputValue(new Date());
        it.completedAt = nowStr;
        it.completedDate = datePart(nowStr);
      } else {
        it.completedAt = '';
        it.completedDate = '';
      }
      return this._commit();
    }

    async toggleImportant(id) {
      const it = this._state.items.find((x) => x.id === id);
      if (!it) return this.getState();
      this._remember();
      it.important = !it.important;
      return this._commit();
    }

    async addImage(id, { name, dataUrl }) {
      const it = this._state.items.find((x) => x.id === id);
      if (!it) return this.getState();
      this._remember();
      it.images.push({
        id: uid('img'),
        name: name || 'image.jpg',
        dataUrl,
        addedAt: toLocalInputValue(new Date())
      });
      return this._commit();
    }

    async removeImage(id, imageId) {
      const it = this._state.items.find((x) => x.id === id);
      if (!it) return this.getState();
      this._remember();
      it.images = it.images.filter((img) => img.id !== imageId);
      return this._commit();
    }

    async remove(id) {
      const idx = this._state.items.findIndex((x) => x.id === id);
      if (idx === -1) return this.getState();
      this._remember();
      this._state.items.splice(idx, 1);
      return this._commit();
    }

    async clearDone() {
      if (!this._state.items.some((x) => x.done)) return this.getState();
      this._remember();
      this._state.items = this._state.items.filter((x) => !x.done);
      return this._commit();
    }

    async reorder(draggedId, targetId) {
      if (draggedId === targetId) return this.getState();
      const sorted = [...this._state.items].sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
      const from = sorted.findIndex((x) => x.id === draggedId);
      const to = sorted.findIndex((x) => x.id === targetId);
      if (from === -1 || to === -1) return this.getState();
      this._remember();
      const [moved] = sorted.splice(from, 1);
      sorted.splice(to, 0, moved);
      sorted.forEach((it, idx) => {
        it.order = idx;
      });
      this._state.items = sorted;
      return this._commit();
    }

    async updateSettings(patch) {
      this._state.settings = Object.assign({}, this._state.settings, patch);
      return this._commit();
    }
  }

  global.TodoTimeUtils = { pad2, toLocalInputValue, offsetDate, defaultDueValue, shiftLocalDateTime };
  global.TodoStore = new LiteTodoStore();
})(window);
