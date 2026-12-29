/**
 * TODOT 内置定制 24 小时制日期/时间选择器（彻底替代难用的原生 datetime-local）
 * - 支持高频日期快选（今天 / 明天 / 后天 / 下周一）+ 内置主题适配月历
 * - 支持高频时刻 2×4 矩阵 + 相对此刻快捷项（30分后 / 1小时后 / 2小时后 / -1天 / +1天）
 * - simple 模式：一次只露日期或时刻其中一样（showSection），给明细页用
 * - 支持 HH : MM 拨盘直接鼠标滚轮调节、直接键入 4 位数字自动跳格、上下方向键微调
 */
(function (global) {
  'use strict';

  const WEEKDAYS_CN = ['日', '一', '二', '三', '四', '五', '六'];
  const TIME_SLOTS = ['09:30', '12:00', '14:00', '15:30', '17:30', '19:00', '21:00', '23:00'];

  function pad2(n) {
    return String(n).padStart(2, '0');
  }

  function toLocalValue(dt) {
    return `${dt.getFullYear()}-${pad2(dt.getMonth() + 1)}-${pad2(dt.getDate())}T${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
  }

  function parseLocalValue(str) {
    if (str && str.includes('T')) {
      const [dp, tp] = str.split('T');
      const [y, m, d] = dp.split('-').map(Number);
      const [hh, mm] = tp.split(':').map(Number);
      if (y && m && d) {
        return new Date(y, m - 1, d, hh || 0, mm || 0, 0, 0);
      }
    }
    const now = new Date();
    const passed = now.getHours() > 17 || (now.getHours() === 17 && now.getMinutes() >= 30);
    if (passed) now.setDate(now.getDate() + 1);
    now.setHours(17, 30, 0, 0);
    return now;
  }

  function sameDay(a, b) {
    return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  }

  function dateKey(d) {
    return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
  }

  function nextMondayDate(now) {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    const dow = d.getDay(); // 0=Sun..6=Sat
    const delta = dow === 0 ? 1 : 8 - dow;
    d.setDate(d.getDate() + delta);
    return d;
  }

  function formatReadableDate(dt, now) {
    const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    const tom = new Date(today);
    tom.setDate(today.getDate() + 1);
    const afterTom = new Date(today);
    afterTom.setDate(today.getDate() + 2);
    const yes = new Date(today);
    yes.setDate(today.getDate() - 1);

    const md = `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())}`;
    const wd = `周${WEEKDAYS_CN[dt.getDay()]}`;
    if (sameDay(dt, today)) return `今天 ${md} · ${wd}`;
    if (sameDay(dt, tom)) return `明天 ${md} · ${wd}`;
    if (sameDay(dt, afterTom)) return `后天 ${md} · ${wd}`;
    if (sameDay(dt, yes)) return `昨天 ${md} · ${wd}`;
    if (dt.getFullYear() !== now.getFullYear()) {
      return `${dt.getFullYear()}.${md} · ${wd}`;
    }
    return `${md} · ${wd}`;
  }

  class TodotTimePicker {
    constructor(container, options = {}) {
      this.container = container;
      this.onChange = typeof options.onChange === 'function' ? options.onChange : () => {};
      this.onLayout = typeof options.onLayout === 'function' ? options.onLayout : () => {};
      // 选定了一个结果（点了某天、某个时刻，或在分钟里回车），外层可以借此收起
      this.onPick = typeof options.onPick === 'function' ? options.onPick : () => {};
      this.compact = Boolean(options.compact);
      this.simple = Boolean(options.simple);
      this.noOverdueWarn = Boolean(options.noOverdueWarn);
      this.slots = options.slots || TIME_SLOTS;
      this.value = toLocalValue(parseLocalValue(options.value));
      this.calendarOpen = false;
      const initDt = parseLocalValue(this.value);
      this.viewYear = initDt.getFullYear();
      this.viewMonth = initDt.getMonth();
      this._buildDom();
      this._bindEvents();
      this.render();
    }

    _buildDom() {
      this.container.innerHTML = `
        <div class="tp-root ${this.compact ? 'is-compact' : ''} ${this.simple ? 'is-simple' : ''}">
          <!-- 顶部读数 + 24小时精确拨盘 -->
          <div class="tp-head">
            <button type="button" class="tp-date-readout" data-tp-act="toggle-cal" title="点击展开/收起日历">
              <span class="tp-date-text">今天 12.25 · 周五</span>
              <span class="tp-cal-caret">▾</span>
            </button>

            <div class="tp-dial" title="悬停滚轮可快速调时分，或直接键入数字">
              <button type="button" class="tp-nudge" data-tp-nudge="-30" title="提前 30 分钟">−</button>
              <div class="tp-hm-box">
                <input type="text" class="tp-hm-input" data-tp-hm="h" inputmode="numeric" maxlength="2" aria-label="小时" />
                <span class="tp-hm-colon">:</span>
                <input type="text" class="tp-hm-input" data-tp-hm="m" inputmode="numeric" maxlength="2" aria-label="分钟" />
              </div>
              <button type="button" class="tp-nudge" data-tp-nudge="30" title="延后 30 分钟">+</button>
            </div>
          </div>

          <!-- 日期快选行 -->
          <div class="tp-day-row">
            <button type="button" class="tp-pill" data-tp-day="today">今天</button>
            <button type="button" class="tp-pill" data-tp-day="tomorrow">明天</button>
            <button type="button" class="tp-pill" data-tp-day="after">后天</button>
            <button type="button" class="tp-pill" data-tp-day="nextmon">下周一</button>
          </div>

          <!-- 内置可折叠月历 -->
          <div class="tp-cal-panel hidden">
            <div class="tp-cal-nav">
              <button type="button" class="tp-cal-arrow" data-tp-month="-1" title="上个月">‹</button>
              <span class="tp-cal-title">2026年 12月</span>
              <div class="tp-cal-nav-right">
                <button type="button" class="tp-cal-today" data-tp-day="today">今</button>
                <button type="button" class="tp-cal-arrow" data-tp-month="1" title="下个月">›</button>
              </div>
            </div>
            <div class="tp-cal-weekdays">
              <span>一</span><span>二</span><span>三</span><span>四</span><span>五</span><span>六</span><span>日</span>
            </div>
            <div class="tp-cal-grid"></div>
          </div>

          <!-- 高频时刻 2×4 矩阵 -->
          <div class="tp-slot-grid">
            ${this.slots.map((t) => `<button type="button" class="tp-slot" data-tp-slot="${t}">${t}</button>`).join('')}
          </div>

          <!-- 相对此刻快捷行 -->
          <div class="tp-rel-row">
            <button type="button" class="tp-rel-btn" data-tp-rel="30">30分后</button>
            <button type="button" class="tp-rel-btn" data-tp-rel="60">1小时后</button>
            <button type="button" class="tp-rel-btn" data-tp-rel="120">2小时后</button>
            <button type="button" class="tp-rel-btn" data-tp-shiftday="-1">-1天</button>
            <button type="button" class="tp-rel-btn" data-tp-shiftday="1">+1天</button>
          </div>
        </div>
      `;

      const q = (sel) => this.container.querySelector(sel);
      this.el = {
        root: q('.tp-root'),
        dateReadout: q('.tp-date-readout'),
        dateText: q('.tp-date-text'),
        calCaret: q('.tp-cal-caret'),
        hourInput: q('[data-tp-hm="h"]'),
        minInput: q('[data-tp-hm="m"]'),
        calPanel: q('.tp-cal-panel'),
        calTitle: q('.tp-cal-title'),
        calGrid: q('.tp-cal-grid')
      };
    }

    _emit(newDt, closeCalendar = false) {
      this.value = toLocalValue(newDt);
      this.viewYear = newDt.getFullYear();
      this.viewMonth = newDt.getMonth();
      if (closeCalendar && this.calendarOpen) {
        this.calendarOpen = false;
      }
      this.render();
      this.onChange(this.value);
      this.onLayout();
      if (closeCalendar && this.el.root.classList.contains('is-simple')) this.onPick();
    }

    /** simple 模式下露出哪一样：'date' / 'time' / 'full' / ''（都收起） */
    showSection(name, opts = {}) {
      if (this.container.contains(document.activeElement)) document.activeElement.blur(); // 先把打到一半的存下
      this.el.root.dataset.section = name;
      this.el.root.classList.toggle('is-simple', this.simple && name !== 'full');
      this.noOverdueWarn = Boolean(opts.noOverdueWarn);
      this.calendarOpen = name === 'date';
      if (this.calendarOpen) {
        const dt = parseLocalValue(this.value);
        this.viewYear = dt.getFullYear();
        this.viewMonth = dt.getMonth();
      }
      this.render();
      if (name === 'time') this.el.hourInput.focus();
      this.onLayout();
    }

    setValue(val, opts = {}) {
      const dt = parseLocalValue(val);
      this.value = toLocalValue(dt);
      if (opts.resetCalendar) {
        this.calendarOpen = false;
        this.viewYear = dt.getFullYear();
        this.viewMonth = dt.getMonth();
      }
      this.render();
    }

    getValue() {
      return this.value;
    }

    closeCalendar() {
      if (!this.calendarOpen) return;
      this.calendarOpen = false;
      this.render();
      this.onLayout();
    }

    _applyHourMin(h, m) {
      const dt = parseLocalValue(this.value);
      const nh = Math.max(0, Math.min(23, Number(h) || 0));
      const nm = Math.max(0, Math.min(59, Number(m) || 0));
      dt.setHours(nh, nm, 0, 0);
      this._emit(dt);
    }

    _stepField(field, delta) {
      const dt = parseLocalValue(this.value);
      if (field === 'h') {
        dt.setTime(dt.getTime() + delta * 3600 * 1000);
      } else {
        dt.setTime(dt.getTime() + delta * 60 * 1000);
      }
      this._emit(dt);
    }

    _bindEvents() {
      this.container.addEventListener('click', (e) => {
        const target = e.target.closest('button');
        if (!target) return;

        if (target.dataset.tpAct === 'toggle-cal') {
          this.calendarOpen = !this.calendarOpen;
          if (this.calendarOpen) {
            const dt = parseLocalValue(this.value);
            this.viewYear = dt.getFullYear();
            this.viewMonth = dt.getMonth();
          }
          this.render();
          this.onLayout();
          return;
        }

        if (target.dataset.tpNudge) {
          this._stepField('m', Number(target.dataset.tpNudge));
          return;
        }

        if (target.dataset.tpDay) {
          const dt = parseLocalValue(this.value);
          const now = new Date();
          const base = new Date(now.getFullYear(), now.getMonth(), now.getDate());
          if (target.dataset.tpDay === 'tomorrow') base.setDate(base.getDate() + 1);
          else if (target.dataset.tpDay === 'after') base.setDate(base.getDate() + 2);
          else if (target.dataset.tpDay === 'nextmon') {
            const nm = nextMondayDate(now);
            base.setFullYear(nm.getFullYear(), nm.getMonth(), nm.getDate());
          }
          dt.setFullYear(base.getFullYear(), base.getMonth(), base.getDate());
          this._emit(dt, true);
          return;
        }

        if (target.dataset.tpMonth) {
          const d = new Date(this.viewYear, this.viewMonth + Number(target.dataset.tpMonth), 1);
          this.viewYear = d.getFullYear();
          this.viewMonth = d.getMonth();
          this._renderCalendar();
          this.onLayout();
          return;
        }

        if (target.dataset.tpPickdate) {
          const [y, m, d] = target.dataset.tpPickdate.split('-').map(Number);
          const dt = parseLocalValue(this.value);
          dt.setFullYear(y, m - 1, d);
          this._emit(dt, true);
          return;
        }

        if (target.dataset.tpSlot) {
          const [hh, mm] = target.dataset.tpSlot.split(':').map(Number);
          this._applyHourMin(hh, mm);
          if (this.el.root.classList.contains('is-simple')) this.onPick();
          return;
        }

        if (target.dataset.tpRel) {
          const dt = new Date(Date.now() + Number(target.dataset.tpRel) * 60 * 1000);
          dt.setSeconds(0, 0);
          this._emit(dt, true);
          return;
        }

        if (target.dataset.tpShiftday) {
          const dt = parseLocalValue(this.value);
          dt.setDate(dt.getDate() + Number(target.dataset.tpShiftday));
          this._emit(dt);
        }
      });

      // HH / MM 拨盘交互：直接打字、自动跳格、上下方向键、鼠标滚轮
      const bindDialInput = (input, field) => {
        input.addEventListener('focus', () => input.select());

        input.addEventListener('wheel', (e) => {
          e.preventDefault();
          const dir = e.deltaY < 0 ? 1 : -1;
          const step = field === 'h' ? dir : dir * (e.shiftKey ? 1 : 5);
          this._stepField(field, step);
        }, { passive: false });

        input.addEventListener('keydown', (e) => {
          if (e.key === 'ArrowUp') {
            e.preventDefault();
            this._stepField(field, field === 'h' ? 1 : (e.shiftKey ? 1 : 5));
          } else if (e.key === 'ArrowDown') {
            e.preventDefault();
            this._stepField(field, field === 'h' ? -1 : (e.shiftKey ? -1 : -5));
          } else if (e.key === 'Enter') {
            e.preventDefault();
            commitInput();
            input.blur();
            this.onPick();
          } else if (field === 'm' && e.key === 'Backspace' && input.value === '') {
            this.el.hourInput.focus();
            this.el.hourInput.select();
          }
        });

        const commitInput = () => {
          const digits = input.value.replace(/\D/g, '');
          const dt = parseLocalValue(this.value);
          if (!digits) {
            input.value = pad2(field === 'h' ? dt.getHours() : dt.getMinutes());
            return;
          }
          const num = Math.min(field === 'h' ? 23 : 59, parseInt(digits, 10));
          if (num === (field === 'h' ? dt.getHours() : dt.getMinutes())) {
            input.value = pad2(num); // 没改就不算一次改动
            return;
          }
          if (field === 'h') this._applyHourMin(num, dt.getMinutes());
          else this._applyHourMin(dt.getHours(), num);
        };

        input.addEventListener('input', () => {
          const digits = input.value.replace(/\D/g, '').slice(0, 2);
          if (input.value !== digits) input.value = digits;
          if (digits.length === 2) {
            const num = parseInt(digits, 10);
            const dt = parseLocalValue(this.value);
            if (field === 'h') {
              this._applyHourMin(Math.min(23, num), dt.getMinutes());
              this.el.minInput.focus();
              this.el.minInput.select();
            } else {
              this._applyHourMin(dt.getHours(), Math.min(59, num));
            }
          }
        });

        input.addEventListener('blur', commitInput);
      };

      bindDialInput(this.el.hourInput, 'h');
      bindDialInput(this.el.minInput, 'm');
    }

    _renderCalendar() {
      const y = this.viewYear;
      const m = this.viewMonth;
      this.el.calTitle.textContent = `${y}年 ${pad2(m + 1)}月`;

      const now = new Date();
      const todayKey = dateKey(now);
      const selectedKey = dateKey(parseLocalValue(this.value));

      const firstDay = new Date(y, m, 1);
      // 周一为第一列：Mon=0..Sun=6
      const lead = (firstDay.getDay() + 6) % 7;
      const start = new Date(y, m, 1 - lead);

      const cells = [];
      for (let i = 0; i < 42; i++) {
        const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
        const key = dateKey(d);
        const isCurMonth = d.getMonth() === m;
        const isToday = key === todayKey;
        const isSel = key === selectedKey;
        const isPast = key < todayKey;
        cells.push(`
          <button
            type="button"
            class="tp-cal-cell ${isCurMonth ? '' : 'is-other'} ${isToday ? 'is-today' : ''} ${isSel ? 'is-selected' : ''} ${isPast ? 'is-past' : ''}"
            data-tp-pickdate="${key}"
          >${d.getDate()}</button>
        `);
      }
      this.el.calGrid.innerHTML = cells.join('');
    }

    render() {
      const dt = parseLocalValue(this.value);
      const now = new Date();
      const selKey = dateKey(dt);
      const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
      const tom = new Date(today);
      tom.setDate(today.getDate() + 1);
      const after = new Date(today);
      after.setDate(today.getDate() + 2);
      const nextMon = nextMondayDate(now);

      this.el.dateText.textContent = formatReadableDate(dt, now);
      this.el.dateReadout.classList.toggle('is-overdue', !this.noOverdueWarn && dt.getTime() < now.getTime());
      this.el.dateReadout.classList.toggle('cal-open', this.calendarOpen);
      this.el.calCaret.textContent = this.calendarOpen ? '▴' : '▾';

      if (document.activeElement !== this.el.hourInput) {
        this.el.hourInput.value = pad2(dt.getHours());
      }
      if (document.activeElement !== this.el.minInput) {
        this.el.minInput.value = pad2(dt.getMinutes());
      }

      const dayKeys = {
        today: dateKey(today),
        tomorrow: dateKey(tom),
        after: dateKey(after),
        nextmon: dateKey(nextMon)
      };
      this.container.querySelectorAll('[data-tp-day]').forEach((btn) => {
        const k = btn.dataset.tpDay;
        if (dayKeys[k]) btn.classList.toggle('active', selKey === dayKeys[k]);
      });

      const curHm = `${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
      this.container.querySelectorAll('[data-tp-slot]').forEach((btn) => {
        btn.classList.toggle('active', btn.dataset.tpSlot === curHm);
      });

      this.el.calPanel.classList.toggle('hidden', !this.calendarOpen);
      if (this.calendarOpen) {
        this._renderCalendar();
      }
    }
  }

  /** 「明天 12.28 · 周一」这样的读法，外层显示日期时共用 */
  TodotTimePicker.readableDate = (value) => formatReadableDate(parseLocalValue(value), new Date());

  global.TodotTimePicker = TodotTimePicker;
})(window);
