/**
 * 记事本的打字手感：列表续行、编号顺延、缩进、打勾、挪行，写法照 Markdown。
 *
 * 全是纯函数：吃进 { text, start, end }，吐出新的 { text, start, end }；
 * 不归它管就返回 null，交还给编辑器自己处理。接到界面上是 noteeditor.js 的事。
 */
(function (root) {
  'use strict';

  const INDENT = /^[ \t\u3000]*/;

  /** 认一行开头的列表记号；len 是缩进加记号的总长，正文从那里开始 */
  function parse(line) {
    const indent = INDENT.exec(line)[0];
    const rest = line.slice(indent.length);
    let it = null;
    let m;
    if ((m = /^([-*+•·])([ \t]+)/.exec(rest))) {
      it = { kind: 'bullet', mark: m[1], gap: m[2] };
    } else if ((m = /^(>)([ \t]+)/.exec(rest))) {
      it = { kind: 'quote', mark: m[1], gap: m[2] };
    } else if (
      // 西文写法要带空格（“1.5 倍”不算）；中文写法不用，但“5、6 月”不算
      (m = /^()(\d{1,3})([.)])([ \t]+)/.exec(rest)) ||
      (m = /^()(\d{1,3})([、）．])(?!\d)([ \t]*)/.exec(rest)) ||
      (m = /^(（)(\d{1,3})(）)([ \t]*)/.exec(rest))
    ) {
      it = { kind: 'number', open: m[1], num: Number(m[2]), close: m[3], gap: m[4] };
    }
    if (!it) return null;
    const box = it.kind === 'quote' ? null : /^\[([ xX])\](?:[ \t]+|$)/.exec(rest.slice(m[0].length));
    it.indent = indent;
    it.pad = indent.length;
    it.inner = m[0].length; // 记号自己多宽，下一级就缩进多少
    it.box = box ? (box[1] === ' ' ? ' ' : 'x') : null;
    it.len = indent.length + m[0].length + (box ? box[0].length : 0);
    return it;
  }

  function markOf(it, num) {
    return it.kind === 'number' ? `${it.open}${num}${it.close}${it.gap}` : `${it.mark}${it.gap}`;
  }

  function withNumber(line, it, num) {
    return it.indent + markOf(it, num) + line.slice(it.pad + it.inner);
  }

  const padOf = (line) => INDENT.exec(line)[0].length;
  const isBlank = (line) => !line.trim();

  function open(s) {
    const lines = s.text.split('\n');
    const at = (pos) => {
      const row = s.text.slice(0, pos).split('\n').length - 1;
      return { row, col: pos - (s.text.lastIndexOf('\n', pos - 1) + 1) };
    };
    const a = at(s.start);
    const b = at(s.end);
    // 从上往下整行选中时，末尾那个空落点不算在内
    const last = b.row > a.row && b.col === 0 ? b.row - 1 : b.row;
    return { lines, a, b, first: a.row, last };
  }

  const offset = (lines, row, col) => lines.slice(0, row).reduce((n, l) => n + l.length + 1, 0) + col;

  /** 只动了行首时，光标按离行尾的距离放回去；从行首拉起的选区仍从行首起 */
  function close(o, next, shift = 0) {
    const ranged = o.a.row !== o.b.row || o.a.col !== o.b.col;
    const place = ({ row, col }) => {
      const to = row + shift;
      if (ranged && col === 0) return offset(next, to, 0);
      return offset(next, to, Math.max(0, next[to].length - (o.lines[row].length - col)));
    };
    return { text: next.join('\n'), start: place(o.a), end: place(o.b) };
  }

  /** 一段连着的列表，从头到尾重排编号；fresh 里的行是刚挪来的，前面没有同级就从 1 起 */
  function renumber(lines, row, fresh) {
    const inBlock = (i) => i >= 0 && i < lines.length && !isBlank(lines[i]) && (parse(lines[i]) || padOf(lines[i]) > 0);
    let i = row;
    while (inBlock(i - 1)) i -= 1;
    const levels = [];
    for (; inBlock(i); i += 1) {
      const it = parse(lines[i]);
      if (!it) continue;
      while (levels.length && levels[levels.length - 1].pad > it.pad) levels.pop();
      let level = levels[levels.length - 1];
      if (!level || level.pad < it.pad) levels.push((level = { pad: it.pad, num: null }));
      if (it.kind !== 'number') {
        level.num = null;
        continue;
      }
      level.num = level.num !== null ? level.num + 1 : fresh.has(i) ? 1 : it.num;
      if (level.num !== it.num) lines[i] = withNumber(lines[i], it, level.num);
    }
  }

  /** 中间插了一条，后面原本连号的同级依次加一；断了号的就到此为止 */
  function pushDown(lines, row, num) {
    const pad = padOf(lines[row]);
    let was = num - 1;
    let now = num;
    for (let i = row + 1; i < lines.length && !isBlank(lines[i]); i += 1) {
      const it = parse(lines[i]);
      if (!it || it.pad > pad) continue;
      if (it.pad < pad || it.kind !== 'number' || it.num !== was + 1) return;
      was = it.num;
      now += 1;
      lines[i] = withNumber(lines[i], it, now);
    }
  }

  function enter(s) {
    const text = s.text.slice(0, s.start) + s.text.slice(s.end);
    const o = open({ text, start: s.start, end: s.start });
    const { lines } = o;
    const { row, col } = o.a;
    const line = lines[row];
    const it = parse(line);
    if (!it) {
      // 普通段落：跟着上一行的缩进走
      const pad = INDENT.exec(line)[0];
      if (!pad || col < pad.length || isBlank(line)) return null;
      return { text: `${text.slice(0, s.start)}\n${pad}${text.slice(s.start)}`, start: s.start + 1 + pad.length, end: s.start + 1 + pad.length };
    }
    if (col < it.len) return null;
    if (isBlank(line.slice(it.len))) {
      // 空着又按一次回车：里层退到外层，最外层就结束列表
      if (it.pad) return indent({ text, start: s.start, end: s.start }, true);
      lines[row] = '';
      const at = offset(lines, row, 0);
      return { text: lines.join('\n'), start: at, end: at };
    }
    const num = it.kind === 'number' ? it.num + 1 : 0;
    const head = it.indent + markOf(it, num) + (it.box ? '[ ] ' : '');
    lines.splice(row, 1, line.slice(0, col), head + line.slice(col).replace(/^[ \t]+/, ''));
    if (it.kind === 'number') pushDown(lines, row + 1, num);
    const at = offset(lines, row + 1, head.length);
    return { text: lines.join('\n'), start: at, end: at };
  }

  /** Tab / Shift+Tab：列表连同下一级一起进退，进多少看上一条的记号有多宽 */
  function indent(s, back) {
    const o = open(s);
    const lines = [...o.lines];
    const it = parse(lines[o.first]);
    if (!it && !back && o.first === o.last) {
      return { text: `${s.text.slice(0, s.start)}  ${s.text.slice(s.end)}`, start: s.start + 2, end: s.start + 2 };
    }
    const pad = padOf(lines[o.first]);
    let to = back ? Math.max(0, pad - 2) : pad + 2;
    for (let i = o.first - 1; it && i >= 0 && !isBlank(lines[i]); i -= 1) {
      const up = parse(lines[i]);
      if (!up || up.pad > pad || (back && up.pad === pad)) continue;
      if (back) to = up.pad;
      else if (up.pad === pad) to = pad + up.inner;
      break;
    }
    let last = o.last;
    if (it) while (last + 1 < lines.length && !isBlank(lines[last + 1]) && padOf(lines[last + 1]) > pad) last += 1;
    const fresh = new Set();
    for (let i = o.first; i <= last; i += 1) {
      if (isBlank(lines[i]) && o.first !== o.last) continue;
      const own = padOf(lines[i]);
      lines[i] = to > pad ? ' '.repeat(to - pad) + lines[i] : lines[i].slice(Math.min(own, pad - to));
      if (own === pad) fresh.add(i);
    }
    if (it) renumber(lines, o.first, fresh);
    return close(o, lines);
  }

  /** 紧挨着记号按退格：把整个记号去掉，字留下 */
  function backspace(s) {
    if (s.start !== s.end) return null;
    const o = open(s);
    const line = o.lines[o.first];
    const it = parse(line);
    if (!it || o.a.col !== it.len || !/[ \t]$/.test(line.slice(0, it.len))) return null;
    const cut = it.len - it.pad;
    return { text: s.text.slice(0, s.start - cut) + s.text.slice(s.start), start: s.start - cut, end: s.start - cut };
  }

  /** 上下挪行：字跟着走，编号留在原地 */
  function move(s, dir) {
    const o = open(s);
    const lines = [...o.lines];
    const other = dir < 0 ? o.first - 1 : o.last + 1;
    if (other < 0 || other >= lines.length) return s;
    const from = Math.min(o.first, other);
    const to = Math.max(o.last, other);
    const nums = {};
    for (let i = from; i <= to; i += 1) {
      const it = parse(lines[i]);
      if (it && it.kind === 'number') (nums[it.pad] = nums[it.pad] || []).push(it.num);
    }
    const [moved] = lines.splice(other, 1);
    lines.splice(dir < 0 ? o.last : o.first, 0, moved);
    for (let i = from; i <= to; i += 1) {
      const it = parse(lines[i]);
      if (it && it.kind === 'number') lines[i] = withNumber(lines[i], it, nums[it.pad].shift());
    }
    // 选区末尾停在下一行行首时，那一行没跟着动，得单独算
    const tail = o.b.row > o.last ? { ...o.b, row: o.last, col: o.lines[o.last].length } : o.b;
    return close({ ...o, b: tail }, lines, dir);
  }

  function eachRow(s, change) {
    const o = open(s);
    const lines = [...o.lines];
    const rows = [];
    for (let i = o.first; i <= o.last; i += 1) if (o.first === o.last || !isBlank(lines[i])) rows.push(i);
    if (!rows.length) return null;
    change(lines, rows, rows.map((i) => parse(lines[i])));
    const next = close(o, lines);
    // 记号换了样，光标别留在记号中间，挪到正文开头
    const line = lines[o.first];
    if (s.start === s.end && line !== o.lines[o.first]) {
      const it = parse(line);
      const at = lines.slice(0, o.first).reduce((n, l) => n + l.length + 1, 0) + (it ? it.len : 0);
      if (next.start < at) next.start = next.end = at;
    }
    return next;
  }

  const bare = (line, it) => line.slice(it ? it.len : padOf(line));

  /** 打勾 / 取消；还不是待办框的行，先变成待办框 */
  function check(s) {
    return eachRow(s, (lines, rows, items) => {
      const all = items.every((it) => it && it.box);
      const mark = items.some((it) => it && it.box === ' ') ? 'x' : ' ';
      rows.forEach((i, k) => {
        const it = items[k];
        if (all) {
          const at = it.pad + it.inner + 1;
          lines[i] = lines[i].slice(0, at) + mark + lines[i].slice(at + 1);
        } else if (!it || it.kind === 'quote') {
          lines[i] = `${INDENT.exec(lines[i])[0]}- [ ] ${bare(lines[i], it)}`;
        } else if (!it.box) {
          lines[i] = `${lines[i].slice(0, it.len)}[ ] ${lines[i].slice(it.len)}`;
        }
      });
    });
  }

  /** 整行换成 number / bullet / box；已经全是了就去掉记号 */
  function list(s, kind) {
    return eachRow(s, (lines, rows, items) => {
      const same = (it) => it && (kind === 'box' ? Boolean(it.box) : it.kind === kind && !it.box);
      const off = items.every(same);
      const mark = { number: '1. ', bullet: '- ', box: '- [ ] ' }[kind];
      rows.forEach((i, k) => {
        if (!off && same(items[k])) return;
        lines[i] = INDENT.exec(lines[i])[0] + (off ? '' : mark) + bare(lines[i], items[k]);
      });
      if (!off && kind === 'number') renumber(lines, rows[0], new Set(rows));
    });
  }

  /** 去掉行首的列表、标题记号，只留字 */
  function plain(line) {
    const it = parse(line);
    return bare(line, it).replace(/^#{1,6}[ \t]+/, '').trim();
  }

  /** 给没起名的一页取名：第一行有字的，最多十个字 */
  function nameFrom(text) {
    for (const line of text.split('\n')) {
      const name = plain(line);
      if (name) return [...name].slice(0, 10).join('').trim();
    }
    return '';
  }

  /**
   * 一页的撤销记录。浏览器自带的那份是整个窗口共用的：换了页再按撤销，
   * 会把上一页的字塞进这一页，所以每页自己记一份。摆着的图（pics）没动过就一直是同一个数组。
   */
  class History {
    constructor(state) {
      this.now = state;
      this.past = [];
      this.future = [];
      this.group = null;
    }

    /** group 相同且隔得不久的连着算一步；传 null 就单独成一步 */
    push(state, group = null, at = 0) {
      if (state.text === this.now.text && state.pics === this.now.pics) {
        this.now = state;
        return;
      }
      if (!group || group !== this.group || at - this.at > 900) {
        this.past.push(this.now);
        if (this.past.length > 200) this.past.shift();
      }
      this.now = state;
      this.future = [];
      this.group = group;
      this.at = at;
    }

    /** 光标挪开过，接着打的字另算一步 */
    caret(start, end) {
      if (start === this.now.start && end === this.now.end) return;
      this.now = { ...this.now, start, end };
      this.group = null;
    }

    step(back) {
      const [from, to] = back ? [this.past, this.future] : [this.future, this.past];
      if (!from.length) return null;
      to.push(this.now);
      this.now = from.pop();
      this.group = null;
      return this.now;
    }
  }

  const api = { parse, enter, indent, backspace, move, check, list, plain, nameFrom, History };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotNoteText = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
