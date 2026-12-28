/**
 * 快速输入弹窗里的彩蛋：写了算式，就在字的上方浮出答案。
 * 只给看，不写进待办，也不在界面和说明里提。
 * 日期、号码、区间（12-28、138-1234-5678、3-5 天）不当算式；真要算，在后面加个等号。
 */
(function (root) {
  'use strict';

  const SAME = { '＋': '+', '－': '-', '−': '-', '×': '*', '✕': '*', '＊': '*', '÷': '/', '／': '/', '（': '(', '）': ')', '＝': '=', '．': '.', '％': '%', '＾': '^' };
  const MAX_LEN = 400;

  /** 全角换半角，一个字换一个字，位置不变 */
  function plain(text) {
    return text
      .replace(/[＋－−×✕＊÷／（）＝．％＾]/g, (c) => SAME[c])
      .replace(/[０-９]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0))
      .replace(/(\d|\))(\s*)[xX](?=\s*[\d(])/g, (all, left, gap, at, whole) =>
        left === '0' && !/[\d.]/.test(whole[at - 1] || '') ? all : `${left}${gap}*`);
  }

  /** 切成数、运算符和括号；别的字各算一个 other，把算式隔开 */
  function tokenize(s) {
    const out = [];
    const re = /\s+|(\d{1,3}(?:,\d{3})+(?:\.\d+)?(?!\d)|\d+\.?\d*|\.\d+)|(\*\*|[-+*/^%()=])|[^]/g;
    let m;
    while ((m = re.exec(s))) {
      const at = { start: m.index, end: re.lastIndex };
      if (m[1]) out.push({ ...at, type: 'num', value: Number(m[1].replace(/,/g, '')) });
      else if (m[2]) out.push({ ...at, type: m[2] === '**' ? '^' : m[2] });
      else if (m[0].trim()) out.push({ ...at, type: 'other' });
    }
    return out;
  }

  /** 从第 from 个记号起读一条尽量长的算式；写了一半的、括号没关的都返回 null */
  function parse(tokens, from) {
    let i = from;
    const ops = new Set();
    const type = () => (tokens[i] ? tokens[i].type : '');

    function primary() {
      if (type() === 'num') return tokens[i++].value;
      if (type() !== '(') throw null;
      i++;
      const v = sum();
      if (type() !== ')') throw null;
      i++;
      return v;
    }
    function power() {
      let v = primary();
      let percent = false;
      while (type() === '%') { i++; v /= 100; percent = true; }
      if (type() !== '^') return { v, percent };
      i++;
      ops.add('^');
      return { v: Math.pow(v, signed().v), percent: false };
    }
    function signed() {
      if (type() !== '-') return power();
      i++;
      return { v: -signed().v, percent: false };
    }
    function product() {
      let left = signed();
      while (type() === '*' || type() === '/') {
        const op = tokens[i++].type;
        ops.add(op);
        const right = signed().v;
        left = { v: op === '*' ? left.v * right : left.v / right, percent: false };
      }
      return left;
    }
    function sum() {
      let v = product().v;
      while (type() === '+' || type() === '-') {
        const op = tokens[i++].type;
        ops.add(op);
        const right = product();
        // 100+10% 按计算器的习惯是加一成，得 110
        const step = right.percent ? v * right.v : right.v;
        v = op === '+' ? v + step : v - step;
      }
      return v;
    }

    try {
      const value = sum();
      return { value, ops, next: i };
    } catch (e) {
      if (e !== null) throw e;
      return null;
    }
  }

  /** 月日、年月日、电话号码那样的一串 */
  function looksLikeDate(s) {
    const parts = s.split(/[-/]/);
    if (parts.some((p) => !/^\d+$/.test(p))) return false;
    if (parts.length > 2 || parts.some((p) => /^0\d/.test(p))) return true;
    return Number(parts[0]) >= 1 && Number(parts[0]) <= 12 && Number(parts[1]) >= 1 && Number(parts[1]) <= 31;
  }

  function format(value) {
    if (!Number.isFinite(value)) return '';
    const size = Math.abs(value);
    if (size === 0) return '= 0';
    if (size >= 1e15 || size < 1e-6) {
      const [head, exp] = value.toExponential(4).split('e');
      return `≈ ${Number(head)}×10^${Number(exp)}`;
    }
    // 双精度只有十五六位可信，整数部分越长，留的小数越少
    const digits = Math.max(1, Math.floor(Math.log10(size)) + 1);
    const shown = Number(value.toFixed(Math.max(0, Math.min(6, 15 - digits))));
    const exact = Math.abs(value - shown) <= size * 1e-13;
    return `${exact ? '=' : '≈'} ${shown}`;
  }

  /** 第一行里最后一条算式：{ start, end, label }，没有就是 null */
  function find(text) {
    const line = String(text || '').split('\n', 1)[0];
    if (line.length > MAX_LEN || !/[\d０-９]/.test(line)) return null;
    const s = plain(line);
    const tokens = tokenize(s);
    let found = null;

    for (let i = 0; i < tokens.length; i++) {
      const first = tokens[i];
      if (first.type !== 'num' && first.type !== '(' && first.type !== '-') continue;
      const before = s[first.start - 1] || '';
      // 负号得贴着数、前面空着；“买菜 - 32*3”里的那一横只是隔开
      if (first.type === '-' && ((before && !/\s/.test(before)) || !/[\d.(]/.test(s[first.end] || ''))) continue;
      if (/[\w.:：#]/.test(before)) continue;
      const prev = tokens[i - 1];
      if (prev && prev.type !== 'num' && prev.type !== 'other' && prev.type !== ')') {
        const dash = prev.type === '-' && (!tokens[i - 2] || tokens[i - 2].type === 'other');
        if (!dash) continue;
      }

      const got = parse(tokens, i);
      if (!got || got.ops.size === 0) continue;
      const last = tokens[got.next - 1];
      if (/[\w.:：]/.test(s[last.end] || '')) continue;
      const after = tokens[got.next];
      if (after && /^[-+*/^%)]$/.test(after.type)) continue;

      let asked = false;
      if (after && after.type === '=') {
        // 后面已经写了数，就不多嘴
        if (/^[-\d.(=]/.test(s.slice(after.end).trim())) { i = got.next; continue; }
        asked = true;
      }
      if (!asked && !got.ops.has('*') && !got.ops.has('^') && !got.ops.has('+')) {
        const body = s.slice(first.start, last.end);
        if (body !== s.trim() || body.includes('%') || looksLikeDate(body)) { i = got.next - 1; continue; }
      }
      const label = format(got.value);
      if (label) found = { start: first.start, end: last.end, label };
      i = got.next - 1;
    }
    return found;
  }

  root.TodotQuickMath = { find, format };
})(typeof window !== 'undefined' ? window : globalThis);
