/**
 * TODOT 输入识别：从一句人话里认出日期、时刻、重复与重点，主界面与 Spotlight 弹窗共用。
 *
 * - 只看第一行（标题），明细原样保留；输入框里的字从不改动，提交时才把认出来的词从标题里摘掉。
 * - 拿不准的写法（时间段、每月、每周一三五、昨天、书名号引号里的字）宁可不认，原文留在标题里。
 * - 纯逻辑，不碰 DOM 与 IPC。测试见 app/ui-tests/quickparse.test.js。
 */
(function (root, factory) {
  'use strict';
  const api = factory();
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  root.TodotQuickParse = api;
})(typeof window !== 'undefined' ? window : globalThis, function () {
  'use strict';

  const WEEKDAYS_CN = ['日', '一', '二', '三', '四', '五', '六'];
  const CN_DIGITS = { 零: 0, 〇: 0, 一: 1, 二: 2, 两: 2, 三: 3, 四: 4, 五: 5, 六: 6, 七: 7, 八: 8, 九: 9 };

  // 只说了“明天下午”这类时段、没说几点时的截止时刻，取值与时间选择器的常用时刻一致
  const PERIOD_DEFAULTS = {
    清晨: '09:30', 清早: '09:30', 早晨: '09:30', 早上: '09:30', 早: '09:30',
    上午: '12:00', 中午: '12:00',
    午后: '17:30', 下午: '17:30',
    傍晚: '19:00',
    晚上: '21:00', 晚: '21:00', 夜里: '21:00', 夜晚: '21:00',
    深夜: '23:00', 半夜: '23:00'
  };

  // ---------------------------------------------------------------- 词法片段
  // 不用后行断言 (?<=)：旧版 macOS 的 WKWebView 不支持，会让整个文件解析失败

  const D = '[0-9０-９]';
  const NUM = `(?:${D}{1,2}|[一二两三四五六七八九]?十[一二三四五六七八九]?|[零〇]?[一二两三四五六七八九]|[零〇])`;
  const DAYS = `(${D}{1,3}|[一二两三四五六七八九]百|${NUM})`;
  const PERIOD = '(?:凌晨|清晨|清早|早晨|早上|上午|中午|午后|下午|傍晚|晚上|夜里|夜晚|深夜|半夜|早|晚)';
  const WEEK = '(?:周|星期|礼拜)';
  const WD = '[一二三四五六日天]';
  const NOT_WD_WORD = '(?![次回个遍篇更期志程])'; // 每周一次、一周一个、周日志、周日程
  const COUNTER = '[个人名份条件位项种家次页字块元张]';
  const AFTER = '(?:之后|以后|后(?![端台续]))';
  const WITHIN = '(?:之内|以内|内(?![容部存外置心网]))';
  const BEFORE = '(?:\\s*(?:之前|以前|左右|前(?![端台后期往置面提言任辈景沿线])))?';
  const RANGE_LINK = '\\s*(?:到|至|[-~～—－–])\\s*';

  const re = (src) => new RegExp(src, 'y');

  const RX = {
    url: re('(?:https?|ftp)://[^\\s，。；、）】》]+'),

    past: re(`(?:大?前天|昨[天日晚夜]?|上个?(?:上个?)?${WEEK}(?:${WD}|末)?|上个?月|去年)`),
    unsupportedRecur: re(
      '每(?:' +
        '个?(?:月|季度?|年)' +
        `|隔?(?:${D}+|[一二两三四五六七八九十]+)个?(?:天|日|${WEEK}|月|年|小时|分钟)` +
        `|隔(?:天|日|${WEEK}|月|年)` +
        `|个?${WEEK}末` +
        `|个?${WEEK}${WD}(?:[、和及到至~\\-]?${WEEK}?${WD}(?![点十]))+` +
      ')'
    ),

    recurWeekdays: re('每个?工作日'),
    recurWeekly: re(`每个?${WEEK}(?:(${WD})${NOT_WD_WORD})?(?:一次)?`),
    recurDaily: re('每(?:[天日](?:一次)?|(?=[早晚](?![餐饭])))'),

    relHours: re(`(半个?|一个半|(?:${D}{1,3}(?:\\.${D})?|${NUM})(?:个半|个)?)\\s*(?:小时|钟头|h)\\s*(?:${AFTER}|${WITHIN})`),
    relMinutes: re(`(${D}{1,3}|${NUM})\\s*(?:分钟?|min)\\s*${AFTER}`),
    relDays: re(`${DAYS}\\s*(天|个?星期|个?礼拜|周)\\s*(?:${AFTER}|${WITHIN})`),
    relDates: re(`${DAYS}日(?:(${AFTER})|${WITHIN})`),
    // “过两天”“过一天算一天”是虚指，只认“再过两天”
    passDays: re(`(?:再过|过(?!\\s*[一两]天))\\s*${DAYS}\\s*天(?:${AFTER}|(?!\\s*(?:小?长?假|的|[好苦]日子|瘾|就是)))`),
    weekdayOfThatWeek: re(`的?\\s*${WEEK}${WD}`),

    dayWord: re('(大后天|后天|后日|明天|明日(?!方舟)|明儿|今天|今日(?!头条)|今儿)'),
    dayBeforePeriod: re('([今明后])(?=[早晚](?![餐饭宴安报年]))'),
    weekday: re(`(下下个?|下个?|这个?|本)?${WEEK}(${WD})${NOT_WD_WORD}`),
    weekdayRange: re(`(?:${RANGE_LINK}${WEEK}${WD}|\\s*[至~～\\-—－–]\\s*${WD})`),
    isoDate: re(`(${D}{4})\\s*[-/.年]\\s*(${NUM})\\s*[-/.月]\\s*(${NUM})(?:[日号]|(?![0-9A-Za-z_]|[./-][0-9A-Za-z]))`),
    monthDay: re(`(?:(明年|今年)\\s*)?(${NUM})月(${NUM})(?:[日号]|(?=\\s|$|[，,。.;；、]))`),
    dayOfMonth: re(`(${NUM})号(?![线楼院门口机店馆厅会桌房仓库车位电窗柜文图宿人选手员床台站地球字码公井坑路桥舱船池色])`),

    clock: re(`(?:(${PERIOD})\\s*)?(${D}{1,2})[:：](${D}{2})(?!${D}|[:：]${D})`),
    point: re(
      `(?:(${PERIOD})\\s*)?(${NUM})点` +
        '(?:(钟|整)|(半)|([一三])刻' +
        `|([0-5０-５]${D})(?!${D}|${COUNTER}|分钟)分?` +
        `|(${D}{1,2}|[一二三四五六七八九])分(?!钟)` +
        `|([二三四五]?十[一二三四五六七八九]?|[零〇][一二三四五六七八九])(?!${COUNTER}|分钟|几)分?` +
        ')?'
    ),
    periodOnly: re(`(${PERIOD})(?![餐饭宴茶觉安])`),
    trailBefore: re(BEFORE),
    // “三点建议”“一点东西”里的点不是钟点
    notHour: re('\\s*(?:建议|意见|要求|原因|理由|问题|想法|看法|内容|东西|改进|要点|说明|注意|反馈|思考|总结|结论|教训|共识|区别|不同|优化|需求|之间|一线|多|几|都|也|不|儿|点(?!外卖|餐))'),

    bang: re('[!！]+'),
    rangeLink: re(RANGE_LINK),
    rangeDay: re(`${NUM}[日号]`),
    rangeHead: new RegExp(`${NUM}\\s*(?:个?小时|分钟?|天|日|周|个?星期)?${RANGE_LINK}$`),
    lead: /(?:^|[\s，,。；;、])(在|于|截止(?:到|至)?|截至|最晚|最迟|再过|过)\s*$/
  };

  const QUOTES = { '《': '》', '“': '”', '「': '」', '『': '』', '"': '"', '【': '】', '`': '`' };

  function at(rx, text, i) {
    rx.lastIndex = i;
    return rx.exec(text);
  }

  function pad2(n) {
    return String(n).padStart(2, '0');
  }

  function toNumber(raw) {
    const s = String(raw).replace(/[０-９]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0));
    if (/^\d+(\.\d+)?$/.test(s)) return Number(s);
    const ten = s.indexOf('十');
    if (ten >= 0) {
      const tens = ten === 0 ? 1 : CN_DIGITS[s[0]];
      const ones = ten === s.length - 1 ? 0 : CN_DIGITS[s[ten + 1]];
      return tens * 10 + ones;
    }
    if (s.endsWith('百')) return CN_DIGITS[s[0]] * 100;
    return s.length === 0 ? NaN : CN_DIGITS[s[s.length - 1]];
  }

  function toLocalValue(dt) {
    return `${dt.getFullYear()}-${pad2(dt.getMonth() + 1)}-${pad2(dt.getDate())}T${pad2(dt.getHours())}:${pad2(dt.getMinutes())}`;
  }

  function fromLocalValue(str) {
    const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(str || '');
    return m ? new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], 0, 0) : null;
  }

  function dayStart(dt, addDays = 0) {
    return new Date(dt.getFullYear(), dt.getMonth(), dt.getDate() + addDays);
  }

  function atTime(day, h, m) {
    return new Date(day.getFullYear(), day.getMonth(), day.getDate(), h, m, 0, 0);
  }

  function dayDiff(a, b) {
    return Math.round((dayStart(b).getTime() - dayStart(a).getTime()) / 86400000);
  }

  /** 与 Rust 侧 default_due_for_datetime 一致：当天 17:30，过点顺延到明天 */
  function defaultDue(now) {
    const today = atTime(now, 17, 30);
    return now >= today ? atTime(dayStart(now, 1), 17, 30) : today;
  }

  function validDate(y, mo, d) {
    const dt = new Date(y, mo - 1, d);
    return dt.getFullYear() === y && dt.getMonth() === mo - 1 && dt.getDate() === d ? dt : null;
  }

  // ---------------------------------------------------------------- 各类词的匹配
  // 每个 match* 返回 { kind, end, ... } 或 null

  function matchRecurrence(text, i) {
    let m = at(RX.recurWeekdays, text, i);
    if (m) return { kind: 'recurrence', end: i + m[0].length, rec: 'weekdays' };
    m = at(RX.recurWeekly, text, i);
    if (m) {
      const wd = m[1] ? WEEKDAYS_CN.indexOf(m[1] === '天' ? '日' : m[1]) : null;
      return { kind: 'recurrence', end: i + m[0].length, rec: 'weekly', weekday: wd };
    }
    m = at(RX.recurDaily, text, i);
    if (m) return { kind: 'recurrence', end: i + m[0].length, rec: 'daily', fused: m[0] === '每' };
    return null;
  }

  function matchRelative(text, i, now) {
    // “最近三天内”“过去两小时内”说的是以前
    const prev = text[i - 1] || '';
    if (/[0-9０-９.近这前去]/.test(prev)) return null;
    let m = at(RX.relHours, text, i) || at(RX.relMinutes, text, i) || at(RX.relDays, text, i) || at(RX.relDates, text, i);
    if (m) {
      // “五六天后”“3到5天后”“第三天后”说不准是哪天，整段留在标题里
      const vague = prev === '第' || (/[一二两三四五六七八九十百千几]/.test(prev) && /[一二两三四五六七八九十]/.test(m[1][0]));
      if (vague || RX.rangeHead.test(text.slice(0, i))) return { kind: 'date', end: i + m[0].length, skip: true };
    }
    m = at(RX.relHours, text, i);
    if (m) {
      const q = m[1];
      let hours;
      if (q.startsWith('半')) hours = 0.5;
      else hours = toNumber(q.replace(/个?半?$/, '')) + (q.endsWith('半') ? 0.5 : 0);
      return { kind: 'moment', end: i + m[0].length, minutes: Math.round(hours * 60) };
    }
    m = at(RX.relMinutes, text, i);
    if (m) return { kind: 'moment', end: i + m[0].length, minutes: toNumber(m[1]) };
    m = at(RX.relDays, text, i);
    if (m) {
      const n = toNumber(m[1]) * (m[2] === '天' ? 1 : 7);
      const end = i + m[0].length;
      const wd = m[2] === '天' ? null : at(RX.weekdayOfThatWeek, text, end);
      if (wd) return { kind: 'date', end: end + wd[0].length, skip: true };
      return { kind: 'date', end: i + m[0].length, date: dayStart(now, n) };
    }
    m = at(RX.relDates, text, i);
    if (m && prev !== '月') {
      const n = toNumber(m[1]);
      // “15日后”更像“15 号以后”
      if (m[2] && n > 10) return { kind: 'date', end: i + m[0].length, skip: true };
      return { kind: 'date', end: i + m[0].length, date: dayStart(now, n) };
    }
    m = !prev || /[\s，,。；;、]/.test(prev) ? at(RX.passDays, text, i) : null;
    if (m) return { kind: 'date', end: i + m[0].length, date: dayStart(now, toNumber(m[1])) };
    return null;
  }

  function matchDate(text, i, now, inRange = false) {
    const prev = text[i - 1] || '';
    const ok = (m, date) => (date ? { kind: 'date', end: i + m[0].length, date } : null);

    let m = at(RX.dayWord, text, i);
    if (m) {
      // “说明天气”“以后天天”“三天后天气”
      if (m[1][0] === '明' && /[说聪证表声文发黎光透阐注标鲜]/.test(prev)) return null;
      if (m[1].startsWith('后') && /[以之然最天]/.test(prev)) return null;
      const add = m[1].startsWith('大') ? 3 : { 今: 0, 明: 1, 后: 2 }[m[1][0]];
      return ok(m, dayStart(now, add));
    }

    m = at(RX.dayBeforePeriod, text, i);
    if (m && !/[说聪证表声文发黎光透阐注标鲜至如当以之然最天]/.test(prev)) {
      return Object.assign(ok(m, dayStart(now, { 今: 0, 明: 1, 后: 2 }[m[1]])), { fused: true });
    }

    m = at(RX.weekday, text, i);
    if (m) {
      if (!m[1] && /[上每隔半一二两三四五六七八九十0-9０-９单双]/.test(prev)) return null;
      const range = at(RX.weekdayRange, text, i + m[0].length);
      if (range) return { kind: 'date', end: i + m[0].length + range[0].length, skip: true };
      const wd = WEEKDAYS_CN.indexOf(m[2] === '天' ? '日' : m[2]);
      const mondayBased = (wd + 6) % 7;
      const todayIdx = (now.getDay() + 6) % 7;
      const prefix = m[1] || '';
      if (prefix.startsWith('下')) {
        const weeks = prefix.startsWith('下下') ? 2 : 1;
        return ok(m, dayStart(now, weeks * 7 + mondayBased - todayIdx));
      }
      if (prefix) {
        // 这周里已经过去的那天不当截止日，整个词留在标题里
        if (mondayBased < todayIdx) return { kind: 'date', end: i + m[0].length, skip: true };
        return ok(m, dayStart(now, mondayBased - todayIdx));
      }
      return ok(m, dayStart(now, (mondayBased - todayIdx + 7) % 7));
    }

    if (!inRange && /[0-9０-９.\-/:：第A-Za-z一二三四五六七八九十]/.test(prev)) return null;

    m = at(RX.isoDate, text, i);
    if (m) return ok(m, validDate(toNumber(m[1]), toNumber(m[2]), toNumber(m[3])));

    m = at(RX.monthDay, text, i);
    if (m) {
      const [mo, d] = [toNumber(m[2]), toNumber(m[3])];
      const thisYear = validDate(now.getFullYear(), mo, d);
      const nextYear = validDate(now.getFullYear() + 1, mo, d);
      const past = !thisYear || thisYear < dayStart(now);
      if (m[1] === '今年' && past) return { kind: 'date', end: i + m[0].length, skip: true };
      return ok(m, m[1] === '明年' || past ? nextYear : thisYear);
    }

    m = at(RX.dayOfMonth, text, i);
    if (m) {
      const d = toNumber(m[1]);
      for (let k = 0; k < 3; k++) {
        const first = new Date(now.getFullYear(), now.getMonth() + k, 1);
        const dt = validDate(first.getFullYear(), first.getMonth() + 1, d);
        if (dt && dt >= dayStart(now)) return ok(m, dt);
      }
    }
    return null;
  }

  /** 把“时段 + 数字”落成 24 小时制；ambiguous 表示没说上午下午，留到知道是哪天时再定 */
  function normalizeHour(period, h, min, literal) {
    if (h > 24 || min > 59 || (h === 24 && min > 0)) return null;
    if (h === 24) return { h: 23, m: 59 };
    if (!period) return { h, m: min, ambiguous: !literal && h >= 1 && h <= 11 };
    if (h > 12) return { h, m: min };
    if (/下午|午后|傍晚/.test(period)) return { h: h < 12 && h > 0 ? h + 12 : h, m: min };
    if (period === '中午') return { h: h >= 1 && h <= 3 ? h + 12 : h, m: min };
    if (period === '凌晨') return { h: h === 12 ? 0 : h, m: min };
    if (/晚|夜/.test(period)) {
      if (h === 12 || h === 0) return min === 0 ? { h: 23, m: 59 } : { h: 0, m: min, nextDay: true };
      return h <= 4 ? { h, m: min, nextDay: true } : { h: h + 12, m: min };
    }
    return { h, m: min };
  }

  /** attached：紧跟在日期或重复词后面，此时“下午”“一点”这类单独出现会误判的写法也算数 */
  function matchTime(text, i, attached) {
    const prev = text[i - 1] || '';
    const done = (m, time) => {
      if (!time) return null;
      const end = i + m[0].length;
      return { kind: 'time', end: end + at(RX.trailBefore, text, end)[0].length, time };
    };

    let m = at(RX.clock, text, i);
    if (m && (m[1] || attached || !/[0-9０-９.:：/A-Za-z]/.test(prev))) {
      const h = toNumber(m[2]);
      // “4:00”多半是下午四点，“04:00”“9:30”按字面
      return done(m, normalizeHour(m[1], h, toNumber(m[3]), m[2].length === 2 || h > 6));
    }

    m = at(RX.point, text, i);
    if (m) {
      const [, period, hour, exact, half, quarter, min2, minF, minCn] = m;
      const plain = !exact && !half && !quarter && !min2 && !minF && !minCn;
      const end = i + m[0].length;
      if (!period && !attached && /[0-9０-９.\-/:：第A-Za-z一二三四五六七八九十]/.test(prev)) return null;
      if (!period && !attached && /[第有这那哪几共其以]/.test(prev)) return null;
      if (!period && !attached && /以[上下]$|如下$/.test(text.slice(0, i))) return null;
      if (plain && !period && at(RX.notHour, text, end)) return null;
      if (plain && !period && !attached && hour === '一' && !/^$|[\s，,。；;、]/.test(prev)) return null;
      const minute = half ? 30 : quarter ? toNumber(quarter) * 15 : toNumber(min2 || minF || minCn || '0');
      return done(m, normalizeHour(period, toNumber(hour), minute, false));
    }

    if (attached) {
      m = at(RX.periodOnly, text, i);
      if (m && PERIOD_DEFAULTS[m[1]]) {
        const [h, min] = PERIOD_DEFAULTS[m[1]].split(':').map(Number);
        return done(m, { h, m: min });
      }
    }
    return null;
  }

  function matchImportant(text, i) {
    const m = at(RX.bang, text, i);
    if (!m) return null;
    const end = i + m[0].length;
    const before = i === 0 || /\s/.test(text[i - 1]);
    const after = end === text.length || /\s/.test(text[end]);
    // 句末单个感叹号是语气，不算；空格隔开、写在开头、或句末连打两个才算。!important 和 != 是代码
    if (before && !/[A-Za-z=[(]/.test(text[end] || '')) return { kind: 'important', end };
    if (after && m[0].length >= 2) return { kind: 'important', end };
    return null;
  }

  // ---------------------------------------------------------------- 扫描

  function scan(text, now, ignored) {
    const tokens = [];
    const has = (kind) => tokens.some((t) => t.kind === kind);
    let i = 0;
    let dueEnd = -1; // 上一个日期/重复词的结尾
    let maskEnd = -1; // 上一段“看懂了但不支持”的结尾，紧跟着的日期时刻一并放过

    const adjacent = (from) => from >= 0 && i >= from && !text.slice(from, i).trim();

    while (i < text.length) {
      const close = QUOTES[text[i]];
      if (close) {
        const j = text.indexOf(close, i + 1);
        if (j > i) {
          i = j + 1;
          continue;
        }
      }
      let m = at(RX.url, text, i);
      if (m) {
        i += m[0].length;
        continue;
      }
      m = at(RX.unsupportedRecur, text, i) || at(RX.past, text, i);
      if (m) {
        i += m[0].length;
        maskEnd = i;
        continue;
      }

      const attached = adjacent(dueEnd);
      const hit =
        matchRecurrence(text, i) ||
        matchRelative(text, i, now) ||
        matchDate(text, i, now) ||
        matchTime(text, i, attached || adjacent(maskEnd)) ||
        matchImportant(text, i);

      if (!hit) {
        i += 1;
        continue;
      }

      const start = i;
      let end = hit.end;

      if (hit.kind === 'date' || hit.kind === 'time') {
        // “9点到11点”“28号-30号”是时间段，单个截止时间装不下，整段留在标题里
        const link = at(RX.rangeLink, text, end);
        const next = link && link[0] ? end + link[0].length : -1;
        const tail = next > 0 ? matchRangeTail(text, next, now) : null;
        if (hit.skip || tail) {
          i = tail ? tail.end : end;
          maskEnd = i;
          continue;
        }
        if (hit.kind === 'date') end += at(RX.trailBefore, text, end)[0].length;
      }

      if (hit.kind !== 'important') {
        if (adjacent(maskEnd)) {
          i = end;
          maskEnd = i;
          continue;
        }
        // “准备明天的面试” → “准备面试”
        if (text[end] === '的') end += 1;
      }

      const raw = text.slice(start, end);
      const key = `${hit.kind}:${raw}`;
      const clash =
        has(hit.kind) ||
        (hit.kind === 'moment' && (has('date') || has('time'))) ||
        ((hit.kind === 'date' || hit.kind === 'time') && has('moment'));

      i = end;
      if (clash || ignored.includes(key)) {
        dueEnd = -1;
        // “今晚八点”“每晚十点”是连着的一个词，前半截不认，后半截也不能单独摘走
        if (hit.kind !== 'important' && (clash || hit.fused)) maskEnd = end;
        continue;
      }
      tokens.push(Object.assign({}, hit, { start, end, raw, key }));
      dueEnd = hit.kind === 'date' || hit.kind === 'recurrence' ? end : -1;
    }
    return tokens;
  }

  /** 时间段的后半截：前面必然是连接符，不再检查前一个字符；“30日”这类简写也算 */
  function matchRangeTail(text, i, now) {
    const date = matchDate(text, i, now, true);
    if (date) return date;
    const m = at(RX.clock, text, i) || at(RX.point, text, i) || at(RX.rangeDay, text, i);
    return m ? { end: i + m[0].length } : null;
  }

  // ---------------------------------------------------------------- 标题与截止时间

  function stripTokens(text, tokens) {
    if (!tokens.length) return text.trim();
    const EDGE = /[\s，,、;；:：]/;
    let out = '';
    let pos = 0;
    let cutBefore = false;
    const append = (piece) => {
      let p = piece;
      if (cutBefore) {
        if (!out.trim()) {
          while (p && EDGE.test(p[0])) p = p.slice(1);
        } else if (/\s$/.test(out) || /[，,、;；:：]\s*$/.test(out)) {
          while (p && EDGE.test(p[0])) p = p.slice(1);
        } else if (/[0-9A-Za-z]$/.test(out) && /^[0-9A-Za-z]/.test(p)) {
          p = ` ${p}`;
        }
      }
      out += p;
      if (p) cutBefore = false;
    };
    for (const t of tokens) {
      let piece = text.slice(pos, t.start);
      if (t.kind !== 'important') {
        const lead = RX.lead.exec(piece);
        if (lead) piece = piece.slice(0, piece.lastIndexOf(lead[1]));
      }
      append(piece);
      cutBefore = true;
      pos = t.end;
    }
    append(text.slice(pos));
    // 只有词是从句尾摘走的，才顺手收掉留在末尾的逗号
    if (cutBefore) out = out.replace(/[\s，,、;；:：]+$/, '');
    return out.trim();
  }

  function resolveDue(tokens, base, now) {
    const find = (kind) => tokens.find((t) => t.kind === kind);
    const moment = find('moment');
    if (moment) {
      const dt = new Date(now.getTime() + moment.minutes * 60000);
      dt.setSeconds(0, 0);
      return dt;
    }

    const date = find('date');
    const time = find('time');
    const recur = find('recurrence');
    const today = dayStart(now);

    const workday = (h) => (h >= 1 && h <= 6 ? h + 12 : h); // 没说上下午：1–6 点当下午，7–11 点当上午
    let h = 17;
    let m = 30;
    if (time) {
      h = time.time.ambiguous ? workday(time.time.h) : time.time.h;
      m = time.time.m;
    } else if (base) {
      h = base.getHours();
      m = base.getMinutes();
    }

    // 明说了哪天
    if (date) {
      if (time && time.time.ambiguous && dayDiff(now, date.date) === 0 && time.time.h > 6) {
        if (atTime(date.date, h, m) <= now) h += 12;
      }
      const day = time && time.time.nextDay ? dayStart(date.date, 1) : date.date;
      return atTime(day, h, m);
    }

    // 没说哪天：从手动选过的那天或今天起，取下一个还没过去的时刻
    let day = base && base >= today ? dayStart(base) : today;
    if (recur && recur.rec === 'weekly' && recur.weekday !== null && recur.weekday !== undefined) {
      day = dayStart(now, (recur.weekday - now.getDay() + 7) % 7);
      return atTime(day, h, m) <= now ? atTime(dayStart(day, 7), h, m) : atTime(day, h, m);
    }
    if (atTime(day, h, m) <= now) {
      if (!recur && time && time.time.ambiguous && time.time.h > 6 && atTime(day, h + 12, m) > now) h += 12;
      else day = dayStart(day, 1);
    }
    if (recur && recur.rec === 'weekdays') {
      while (day.getDay() === 0 || day.getDay() === 6) day = dayStart(day, 1);
    }
    return atTime(day, h, m);
  }

  function dayLabel(dt, now, withWeekday) {
    const names = { '-1': '昨天', 0: '今天', 1: '明天', 2: '后天' };
    const near = names[dayDiff(now, dt)];
    const md = `${pad2(dt.getMonth() + 1)}.${pad2(dt.getDate())}`;
    const label = near || (dt.getFullYear() === now.getFullYear() ? md : `${dt.getFullYear()}.${md}`);
    return withWeekday ? `${label} · 周${WEEKDAYS_CN[dt.getDay()]}` : label;
  }

  /** 首行作标题、其余作明细 */
  function splitDraft(raw) {
    const lines = String(raw || '').replace(/\r\n/g, '\n').trim().split('\n');
    return { title: lines[0].trim(), notes: lines.slice(1).join('\n').trim() };
  }

  // ---------------------------------------------------------------- 会话

  /**
   * 一个输入框对应一个会话：记着输入的文字、被叉掉的词、手动选过的时间，算出最终要存的待办。
   * 手动选时间与文字识别谁后发生听谁的；手动选过之后又改了时间词，则以新认出来的为准。
   */
  class QuickParseSession {
    constructor(options = {}) {
      this._now = options.now || (() => new Date());
      this.reset();
    }

    reset() {
      this.raw = '';
      this.ignored = [];
      this.tokens = [];
      this._title = '';
      this._notes = '';
      this._manualDue = '';
      this._manualSig = '';
      this._anchor = null; // 相对时间在认出来的那一刻定死，不随时钟漂移
    }

    setText(raw) {
      const next = String(raw || '');
      if (next === this.raw) return;
      this.raw = next;
      const { title, notes } = splitDraft(next);
      this._title = title;
      this._notes = notes;
      // 叉掉的词被删掉后就忘掉它，下次重新输入照常识别
      this.ignored = this.ignored.filter((k) => title.includes(k.slice(k.indexOf(':') + 1)));
      this._rescan();
    }

    _rescan() {
      this.tokens = scan(this._title, this._now(), this.ignored);
    }

    /** 恢复持久化草稿：里面的“明天”按当初输入时的意思算，不按重新打开的这天算 */
    load({ text = '', dueAt = '', ignored = [] } = {}) {
      this.reset();
      this.ignored = Array.isArray(ignored) ? ignored.slice() : [];
      this.setText(text);
      if (!dueAt) return;
      const sig = this._dueSignature();
      if (sig) this._anchor = { sig, base: '', due: dueAt };
      else if (dueAt !== toLocalValue(defaultDue(this._now()))) this.setManualDue(dueAt);
    }

    reject(key) {
      if (!this.tokens.some((t) => t.key === key)) return;
      this.ignored.push(key);
      this._rescan();
    }

    setManualDue(value) {
      this._manualDue = value || '';
      this._manualSig = this._dueSignature();
    }

    snapshot() {
      return Object.assign({}, this, { ignored: this.ignored.slice(), tokens: this.tokens.slice() });
    }

    restore(snap) {
      Object.assign(this, snap);
    }

    _dueSignature() {
      return this.tokens
        .filter((t) => t.kind !== 'important')
        .map((t) => t.key)
        .join('|');
    }

    get dueAt() {
      const sig = this._dueSignature();
      if (this._manualDue && this._manualSig === sig) return this._manualDue;
      if (!sig) return this._manualDue || toLocalValue(defaultDue(this._now()));
      if (!this._anchor || this._anchor.sig !== sig || this._anchor.base !== this._manualDue) {
        const due = resolveDue(this.tokens, fromLocalValue(this._manualDue), this._now());
        this._anchor = { sig, base: this._manualDue, due: toLocalValue(due) };
      }
      return this._anchor.due;
    }

    get important() {
      return this.tokens.some((t) => t.kind === 'important');
    }

    get recurrence() {
      const t = this.tokens.find((x) => x.kind === 'recurrence');
      return t ? t.rec : '';
    }

    /** 摘掉识别词后的标题；整句都是时间词时保留原文，免得存出一条空标题 */
    get title() {
      return stripTokens(this._title, this.tokens) || this._title;
    }

    get notes() {
      return this._notes;
    }

    /** 展示用标签，文字取自最终生效的截止时间，手动改过时间也不会对不上 */
    get chips() {
      const now = this._now();
      const due = fromLocalValue(this.dueAt);
      const hm = `${pad2(due.getHours())}:${pad2(due.getMinutes())}`;
      const has = (kind) => this.tokens.some((t) => t.kind === kind);
      const label = {
        date: () => dayLabel(due, now, true),
        time: () => (has('date') || has('recurrence') ? hm : `${dayLabel(due, now, false)} ${hm}`),
        moment: () => `${dayLabel(due, now, false)} ${hm}`,
        recurrence: (t) =>
          `↻ ${{ daily: '每日', weekdays: '工作日', weekly: `每周${WEEKDAYS_CN[due.getDay()]}` }[t.rec]}`,
        important: () => '重点'
      };
      const order = ['date', 'time', 'moment', 'recurrence', 'important'];
      return this.tokens
        .slice()
        .sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind))
        .map((t) => ({ key: t.key, kind: t.kind, raw: t.raw, label: label[t.kind](t) }));
    }
  }

  return { QuickParseSession, splitDraft };
});
