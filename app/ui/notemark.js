/**
 * 认 Markdown：一篇分成一行行的块，一行里再分出粗体、链接这些。
 * 只管认和改字，不碰界面；怎么画在 noteeditor.js。
 *
 * 跟标准不一样的几处，都是为了中文好写：
 *   “**重点：**后面接着写”照样算粗体，标准里不算；
 *   “5*3=15，2*4=8”和“a==b”是算式，不当记号；
 *   文字下面的 --- 总是分隔线，不会把上一行变成标题。
 */
(function (root) {
  'use strict';

  const T = typeof module !== 'undefined' && module.exports ? require('./notetext.js') : root.TodotNoteText;

  const FENCE = /^[ \t]*(`{3,}|~{3,})[ \t]*([^`]*)$/;
  const HEAD = /^( {0,3}#{1,6}[ \t]+)/;
  const RULE = /^[ \t]*([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
  const QUOTE = /^[ \t]*(?:>[ \t]?)+/;
  const DELIM_ROW = /^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;

  /** 一行表格切成格：每格是去掉两边空白后的起止位置。\| 和代码里的 | 不算分隔 */
  function cells(line) {
    const cuts = [];
    let tick = 0;
    for (let i = 0; i < line.length; i += 1) {
      if (line[i] === '\\') i += 1;
      else if (line[i] === '`') tick ^= 1;
      else if (line[i] === '|' && !tick) cuts.push(i);
    }
    if (tick) return cells(line.replace(/`/g, ' '));
    const edges = [-1, ...cuts, line.length];
    const out = [];
    for (let i = 0; i + 1 < edges.length; i += 1) {
      let from = edges[i] + 1;
      let to = edges[i + 1];
      const outer = (i === 0 && cuts.length) || i + 2 === edges.length;
      if (outer && !line.slice(from, to).trim()) continue; // 最外面那道竖线
      while (from < to && /\s/.test(line[from])) from += 1;
      while (to > from && /\s/.test(line[to - 1])) to -= 1;
      out.push({ from, to });
    }
    return out;
  }

  /** lines[i] 是表头、下一行是 |---|---| 时，返回 { from, to, align }（都是行号，含两端） */
  function tableAt(lines, i) {
    const rule = lines[i + 1];
    if (rule === undefined || !lines[i].includes('|') || !rule.includes('|') || !DELIM_ROW.test(rule)) return null;
    const cols = cells(rule);
    if (cells(lines[i]).length !== cols.length) return null;
    let to = i + 1;
    while (to + 1 < lines.length && lines[to + 1].includes('|') && lines[to + 1].trim()) to += 1;
    const align = cols.map(({ from, to: end }) => {
      const [l, r] = [rule[from] === ':', rule[end - 1] === ':'];
      return l && r ? 'center' : r ? 'right' : '';
    });
    return { from: i, to, align };
  }

  /**
   * 每行一块：{ kind, lead, ... }，lead 是行首记号的长度，正文从那里开始。
   * kind：p 正文 / h 标题 / list / quote / hr / fence 代码围栏 / code / table。
   * fence、code、table 带着 group，同一段的几行共用一个。
   */
  function blocks(lines) {
    const out = [];
    let fence = null;
    let pads = []; // 外面几层列表各缩进多少
    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      if (fence) {
        const m = FENCE.exec(line);
        const ends = m && !m[2].trim() && m[1][0] === fence.mark[0] && m[1].length >= fence.mark.length;
        fence.to = i;
        out.push({ kind: ends ? 'fence' : 'code', lead: 0, group: fence });
        if (ends) {
          fence.closed = true;
          fence = null;
        }
        continue;
      }
      let m = FENCE.exec(line);
      if (m) {
        fence = { type: 'code', from: i, to: i, mark: m[1], lang: m[2].trim(), closed: false };
        out.push({ kind: 'fence', open: true, lead: 0, group: fence });
        pads = [];
        continue;
      }
      const table = tableAt(lines, i);
      if (table) {
        const group = { type: 'table', ...table };
        for (; i <= table.to; i += 1) out.push({ kind: 'table', lead: 0, group });
        i -= 1;
        pads = [];
        continue;
      }
      if (RULE.test(line)) {
        out.push({ kind: 'hr', lead: 0 });
        pads = [];
        continue;
      }
      if ((m = HEAD.exec(line))) {
        out.push({ kind: 'h', level: m[1].trim().length, lead: m[1].length });
        pads = [];
        continue;
      }
      if ((m = QUOTE.exec(line))) {
        out.push({ kind: 'quote', depth: m[0].replace(/[^>]/g, '').length, lead: m[0].length });
        pads = [];
        continue;
      }
      const it = T.parse(line);
      if (it) {
        while (pads.length && pads[pads.length - 1] >= it.pad) pads.pop();
        out.push({ kind: 'list', it, depth: pads.length, lead: it.len });
        pads.push(it.pad);
        continue;
      }
      if (line.trim() && !/^[ \t\u3000]/.test(line)) pads = [];
      out.push({ kind: 'p', lead: 0 });
    }
    return out;
  }

  const ESCAPABLE = /[!-/:-@[-`{-~]/;
  const WORD = /[A-Za-z0-9]/;
  const DIGIT = /[0-9]/;
  const BARE_URL = /https?:\/\/[^\s<>"'`*|，。；：！？、（）【】《》「」『』“”‘’\u3000]+/y;
  const ANGLE_URL = /<((?:https?:\/\/|mailto:)[^\s<>]+)>/y;
  const TYPES = { '*': ['em', 'strong'], _: ['em', 'strong'], '~': ['', 'strike'], '=': ['', 'mark'] };

  // 自己上的颜色写成 [字]{红}，跟链接 [字](网址) 一个路数，手打也行
  const HUES = { 红: 'red', 绿: 'green', 蓝: 'blue' };
  const HUE_NAMES = { red: '红', green: '绿', blue: '蓝' };
  const HUE_TAIL = /\{(红|绿|蓝)\}/y;

  /** open 处的 [ 配的是哪个 ]，没有返回 -1 */
  function closeAt(text, open) {
    let depth = 0;
    for (let k = open; k < text.length; k += 1) {
      if (text[k] === '\\') k += 1;
      else if (text[k] === '[') depth += 1;
      else if (text[k] === ']' && (depth -= 1) === 0) return k;
    }
    return -1;
  }

  /** [字]{红}、[字](地址) 或 ![字](地址)；从 i 开始认，认不出返回 null */
  function linkAt(text, i) {
    const open = text[i] === '!' ? i + 1 : i;
    const mid = closeAt(text, open);
    if (mid < 0) return null;
    if (open === i && text[mid + 1] === '{') {
      HUE_TAIL.lastIndex = mid + 1;
      const m = HUE_TAIL.exec(text);
      return m && { from: i, to: mid + 1 + m[0].length, label: [open + 1, mid], hue: HUES[m[1]] };
    }
    if (text[mid + 1] !== '(') return null;
    let end = -1;
    let depth = 0;
    for (let k = mid + 1; k < text.length; k += 1) {
      if (text[k] === '\\') k += 1;
      else if (text[k] === '(') depth += 1;
      else if (text[k] === ')' && (depth -= 1) === 0) {
        end = k;
        break;
      }
    }
    if (end < 0) return null;
    const url = text.slice(mid + 2, end).trim().replace(/[ \t]+(?:"[^"]*"|'[^']*')$/, '').replace(/^<(.*)>$/, '$1');
    return { from: i, to: end + 1, label: [open + 1, mid], url };
  }

  /**
   * 一行正文里的格式：[{ type, from, to, marks, url, hue }]，marks 是平时藏起来的记号。
   * type：strong / em / strike / mark / code / link / hue / escape；hue 是 red / green / blue
   */
  function inline(text, base = 0) {
    const out = [];
    const add = (type, from, to, marks, url) => {
      const span = { type, from: from + base, to: to + base, marks: marks.map(([a, b]) => [a + base, b + base]) };
      if (url !== undefined) span.url = url;
      out.push(span);
    };
    const delims = [];
    let i = 0;
    while (i < text.length) {
      const c = text[i];
      if (c === '\\' && ESCAPABLE.test(text[i + 1] || '')) {
        add('escape', i, i + 2, [[i, i + 1]]);
        i += 2;
        continue;
      }
      if (c === '`') {
        let n = 1;
        while (text[i + n] === '`') n += 1;
        let j = i + n;
        while (j < text.length) {
          if (text[j] !== '`') {
            j += 1;
            continue;
          }
          let k = 1;
          while (text[j + k] === '`') k += 1;
          if (k === n) break;
          j += k;
        }
        if (j < text.length) {
          add('code', i, j + n, [[i, i + n], [j, j + n]]);
          i = j + n;
        } else i += n;
        continue;
      }
      if (c === '[' || (c === '!' && text[i + 1] === '[')) {
        const l = linkAt(text, i);
        if (l && l.label[1] > l.label[0]) {
          add(l.hue ? 'hue' : 'link', l.from, l.to, [[l.from, l.label[0]], [l.label[1], l.to]], l.url);
          if (l.hue) out[out.length - 1].hue = l.hue;
          out.push(...inline(text.slice(...l.label), base + l.label[0]).filter((s) => l.hue || s.type !== 'link'));
          i = l.to;
          continue;
        }
      }
      if (c === '<') {
        ANGLE_URL.lastIndex = i;
        const m = ANGLE_URL.exec(text);
        if (m) {
          const to = i + m[0].length;
          add('link', i, to, [[i, i + 1], [to - 1, to]], m[1]);
          i = to;
          continue;
        }
      }
      if (c === 'h' && !WORD.test(text[i - 1] || '')) {
        BARE_URL.lastIndex = i;
        const m = BARE_URL.exec(text);
        if (m) {
          let url = m[0].replace(/(?:[.,;:!?]|~~|==)+$/, '');
          // “(见 https://a.com)”末尾的括号是外面的
          while (url.endsWith(')') && url.split(')').length > url.split('(').length) url = url.slice(0, -1);
          add('link', i, i + url.length, [], url);
          i += url.length;
          continue;
        }
      }
      if (!TYPES[c]) {
        i += 1;
        continue;
      }

      let n = 1;
      while (text[i + n] === c) n += 1;
      const before = text[i - 1] || ' ';
      const after = text[i + n] || ' ';
      const double = c === '~' || c === '=';
      const sum = (double && WORD.test(before) && WORD.test(after)) || (c === '*' && n === 1 && DIGIT.test(before) && DIGIT.test(after));
      if (sum || (double && n !== 2)) {
        i += n;
        continue;
      }
      const inWord = (ch) => c === '_' && WORD.test(ch); // snake_case 不是斜体
      const opens = !/\s/.test(after) && !inWord(before);
      const closes = !/\s/.test(before) && !inWord(after);
      // 两边都挨着字的记号，开合分不清时按标准的“三的倍数”来断：**粗里*有斜*的**
      const clash = (op) => !double && (op.both || (opens && closes)) && (op.size + n) % 3 === 0 && (op.size % 3 || n % 3);
      let at = i;
      let left = n;
      if (closes) {
        while (left > 0) {
          let k = delims.length - 1;
          while (k >= 0 && (delims[k].c !== c || clash(delims[k]))) k -= 1;
          if (k < 0) break;
          const op = delims[k];
          const use = double || (left >= 2 && op.n >= 2) ? 2 : 1;
          op.to -= use;
          op.n -= use;
          add(TYPES[c][use - 1], op.to, at + use, [[op.to, op.to + use], [at, at + use]]);
          at += use;
          left -= use;
          delims.length = op.n ? k + 1 : k;
        }
      }
      if (left && opens) delims.push({ c, n: left, size: n, both: closes, to: at + left });
      i += n;
    }
    return base ? out : out.sort((a, b) => a.from - b.from || b.to - a.to);
  }

  /** Ctrl+B 这类：选中的字套上记号，已经套着就脱掉；没选字就先放一对，光标停在中间 */
  function wrap(s, mark) {
    const { text } = s;
    const type = { '**': 'strong', '*': 'em', '~~': 'strike', '==': 'mark', '`': 'code' }[mark];
    const lines = text.split('\n');
    const block = blocks(lines);
    const rows = [];
    let at = 0;
    lines.forEach((line, i) => {
      const from = Math.max(s.start, at + block[i].lead);
      const to = Math.min(s.end, at + line.length);
      if (at <= s.end && at + line.length >= s.start && from <= to) rows.push({ i, at, from, to });
      at += line.length + 1;
    });
    const edits = [];
    const cut = (from, to) => edits.push({ from, to, put: '' });

    if (s.start === s.end) {
      const row = rows[0];
      if (!row) return null;
      const n = mark.length;
      if (text.slice(s.start - n, s.start) === mark && text.slice(s.start, s.start + n) === mark) {
        return { text: text.slice(0, s.start - n) + text.slice(s.start + n), start: s.start - n, end: s.start - n };
      }
      const lead = block[row.i].lead;
      const on = inline(lines[row.i].slice(lead)).find((x) => x.type === type && x.from + row.at + lead <= s.start && x.to + row.at + lead >= s.start);
      if (!on) return { text: text.slice(0, s.start) + mark + mark + text.slice(s.start), start: s.start + n, end: s.start + n };
      for (const [a, b] of on.marks) cut(a + row.at + lead, b + row.at + lead);
    } else {
      const parts = rows
        .map((r) => {
          let { from, to } = r;
          while (from < to && /\s/.test(text[from])) from += 1;
          while (to > from && /\s/.test(text[to - 1])) to -= 1;
          const lead = r.at + block[r.i].lead;
          const on = inline(lines[r.i].slice(block[r.i].lead)).find((x) => x.type === type && x.from + lead <= from && x.to + lead >= to);
          return { from, to, on: on && on.marks.map(([a, b]) => [a + lead, b + lead]) };
        })
        .filter((p) => p.to > p.from);
      if (!parts.length) return null;
      const off = parts.every((p) => p.on);
      for (const p of parts) {
        if (off) p.on.forEach(([a, b]) => cut(a, b));
        else if (!p.on) {
          edits.push({ from: p.from, to: p.from, put: mark, open: true });
          edits.push({ from: p.to, to: p.to, put: mark });
        }
      }
    }
    // 选区跟着正文走，记号留在外面
    const place = (pos, isStart) => edits.reduce((n, e) => {
      if (e.to < pos || (e.to === pos && (e.from < e.to || (isStart && e.open)))) return n + e.put.length - (e.to - e.from);
      if (e.from < pos) return n - (pos - e.from);
      return n;
    }, pos);
    let next = '';
    let from = 0;
    for (const e of edits.slice().sort((a, b) => a.from - b.from)) {
      next += text.slice(from, e.from) + e.put;
      from = e.to;
    }
    return { text: next + text.slice(from), start: place(s.start, true), end: place(s.end, false) };
  }

  /** Ctrl+K：选中的字变成链接，光标停在填地址的地方；选中的本来就是网址，就停在填字的地方 */
  function link(s) {
    const picked = s.text.slice(s.start, s.end);
    if (picked.includes('\n')) return null;
    const isUrl = /^https?:\/\/\S+$/.test(picked);
    const put = isUrl ? `[](${picked})` : `[${picked}]()`;
    const at = s.start + (isUrl || !picked ? 1 : put.length - 1);
    return { text: s.text.slice(0, s.start) + put + s.text.slice(s.end), start: at, end: at };
  }

  /** 一段正文里的颜色记号换成别的：swap(颜色) 给出前后两截 */
  function swapHues(body, swap) {
    const cuts = inline(body).filter((s) => s.type === 'hue').flatMap((s) => s.marks.map(([x, y], k) => [x, y, swap(s.hue)[k]]));
    let out = '';
    let at = 0;
    for (const [x, y, put] of cuts.sort((p, q) => p[0] - q[0])) {
      out += body.slice(at, x) + put;
      at = y;
    }
    return out + body.slice(at);
  }

  /** 没配上对的方括号都在哪儿；染进去会把 [字]{红} 自己的括号搅乱 */
  function looseBrackets(text) {
    const open = [];
    const out = [];
    for (let k = 0; k < text.length; k += 1) {
      if (text[k] === '\\') k += 1;
      else if (text[k] === '[') open.push(k);
      else if (text[k] === ']' && open.pop() === undefined) out.push(k);
    }
    return out.concat(open);
  }

  /**
   * 给一小段正文 body 里的 [start, end) 换颜色，先不落笔，只算好：
   * 褪掉颜色记号剩下的字 plain，每个字原来什么颜色 dye，选中的是 [a, z)，off 说明这一段本来就全是 hue。
   * start 等于 end 是光标停在那儿：落在哪段颜色里就算选中哪段；没落在颜色里返回 null。
   */
  function soak(body, start, end, hue) {
    const marks = new Set();
    const dyeAt = new Array(body.length).fill('');
    let here = null;
    for (const s of inline(body)) {
      if (s.type !== 'hue') continue;
      for (const [x, y] of s.marks) for (let k = x; k < y; k += 1) marks.add(k);
      dyeAt.fill(s.hue, s.marks[0][1], s.marks[1][0]); // 外层在前，里层盖上去
      if (s.from <= start && s.to >= start) here = s;
    }
    let plain = '';
    const dye = [];
    const caret = { a: 0, z: 0, at: 0 };
    const span = start < end ? [start, end] : here && [here.marks[0][1], here.marks[1][0]];
    if (!span) return null;
    for (let k = 0; k < body.length; k += 1) {
      if (marks.has(k)) continue;
      if (k < span[0]) caret.a += 1;
      if (k < span[1]) caret.z += 1;
      if (k < start) caret.at += 1;
      plain += body[k];
      dye.push(dyeAt[k]);
    }
    let { a, z } = caret;
    while (a < z && /\s/.test(plain[a])) a += 1;
    while (z > a && /\s/.test(plain[z - 1])) z -= 1;
    if (a === z) return null;

    const spans = inline(plain);
    // 代码和光秃秃的网址拆不开，沾上一点就算整个
    for (const s of spans) {
      const whole = s.type === 'code' || (s.type === 'link' && (!s.marks.length || plain[s.from] === '<'));
      if (whole && s.from < z && s.to > a) [a, z] = [Math.min(a, s.from), Math.max(z, s.to)];
    }
    const quiet = new Set(); // 粗体、链接这些自己的记号
    for (const s of spans) for (const [x, y] of s.marks) for (let k = x; k < y; k += 1) quiet.add(k);
    let off = true;
    for (let k = a; k < z; k += 1) if (dye[k] !== hue && !quiet.has(k) && !/\s/.test(plain[k])) off = false;
    return { body, plain, dye, a, z, at: caret.at, spans, quiet, off };
  }

  /** 照 soak 算好的重新落笔；返回新的一段，和每个字现在在哪儿。落完对不上原来的字就返回 null */
  function redye({ plain, dye, a, z, spans, quiet }, hue) {
    const now = dye.map((old, k) => (k >= a && k < z ? hue : old));
    // 记号跟着它管的字走：里面全是一个颜色才一起染，不然颜色在记号两边断开，**粗[体]{红}** 这样
    for (const s of spans) {
      const seen = new Set();
      for (let k = s.from; k < s.to; k += 1) if (!quiet.has(k)) seen.add(now[k]);
      const one = seen.size === 1 ? [...seen][0] : '';
      for (const [x, y] of s.marks) now.fill(one, x, y);
    }
    // C:\用户 这种反斜杠跟着后一个字染，不然它会把紧挨着的方括号吃掉
    const lone = [];
    for (let k = 0; k < plain.length; k += 1) {
      if (plain[k] !== '\\') continue;
      if (ESCAPABLE.test(plain[k + 1] || '')) k += 1;
      else lone.push(k);
    }
    for (const k of lone.reverse()) now[k] = now[k + 1] || '';
    const pos = [];
    let out = '';
    const lay = (from, to) => {
      for (let k = from; k < to; k += 1) {
        pos[k] = out.length;
        out += plain[k];
      }
    };
    for (let k = 0; k < plain.length;) {
      let end = k + 1;
      while (end < plain.length && now[end] === now[k]) end += 1;
      const tail = now[k] ? `]{${HUE_NAMES[now[k]]}}` : '';
      const loose = tail ? looseBrackets(plain.slice(k, end)).map((x) => x + k).sort((x, y) => x - y) : [];
      let from = k;
      for (const stop of [...loose, end]) {
        let [x, y] = [from, stop];
        while (tail && x < y && /\s/.test(plain[x])) x += 1;
        while (tail && y > x && /\s/.test(plain[y - 1])) y -= 1;
        lay(from, x);
        if (tail && x < y) out += '[';
        lay(x, y);
        if (tail && x < y) out += tail;
        lay(y, Math.min(stop + (stop < end ? 1 : 0), end));
        from = stop + 1;
      }
      k = end;
    }
    return swapHues(out, () => ['', '']) === plain ? { out, pos } : null;
  }

  /**
   * 选中的字染成 hue（red / green / blue）；本来就全是这个颜色，就褪掉。
   * 没选字：光标落在哪段颜色里就改哪段，不在颜色里就先放一对空的，接着打的字带颜色。
   * 代码块、分隔线不染，表格一格一格地染。染不了返回 null。
   *
   * 泠镜河上游有家染坊，补色从来不往旧色上叠：整条布先洗白，哪一寸原来是什么色都记着，再一寸一寸染回去。
   * 收工前拿客人送来的底样对一遍字，差一个就不收钱，原样退回。
   * 有一条退了三次。客人急了，说字都对，哪儿差了？师傅把布翻过来给他看：旧色洗掉以后，底下还有一行。
   */
  function tint(s, hue) {
    const { text } = s;
    const lines = text.split('\n');
    const all = blocks(lines);
    const bare = s.start === s.end;
    const parts = [];
    let room = false; // 光标在能染的地方
    let at = 0;
    lines.forEach((line, i) => {
      const { kind, lead, group } = all[i];
      const no = kind === 'code' || kind === 'fence' || kind === 'hr' || (kind === 'table' && i === group.from + 1);
      for (const c of no ? [] : kind === 'table' ? cells(line) : [{ from: lead, to: line.length }]) {
        const from = at + c.from;
        const to = at + c.to;
        const [x, y] = [Math.max(s.start, from), Math.min(s.end, to)];
        if (x > y) continue;
        room = true;
        const part = soak(text.slice(from, to), x - from, y - from, hue);
        if (part && (bare || x < y)) parts.push({ from, to, part });
      }
      at += line.length + 1;
    });

    if (!parts.length) {
      if (!bare || !room) return null;
      const tail = `]{${HUE_NAMES[hue]}}`;
      const empty = text[s.start - 1] === '[' && /^\]\{(红|绿|蓝)\}/.exec(text.slice(s.start, s.start + 4));
      const [from, to] = empty ? [s.start - 1, s.start + empty[0].length] : [s.start, s.start];
      const put = empty && HUES[empty[1]] === hue ? '' : `[${tail}`; // 放了一对又没打字，再点就收走
      const caret = from + (put ? 1 : 0);
      return { text: text.slice(0, from) + put + text.slice(to), start: caret, end: caret };
    }

    const off = parts.every((p) => p.part.off);
    let next = '';
    let done = 0;
    let [start, end] = [-1, -1];
    for (const { from, to, part } of parts) {
      const made = redye(part, off ? '' : hue);
      if (!made) return null;
      next += text.slice(done, from);
      const { pos } = made;
      if (bare) start = end = next.length + (part.at > part.a ? pos[part.at - 1] + 1 : pos[part.at]);
      else {
        if (start < 0) start = next.length + pos[part.a];
        end = next.length + pos[part.z - 1] + 1;
      }
      next += made.out;
      done = to;
    }
    return { text: next + text.slice(done), start, end };
  }

  /** 整页的颜色记号换成别的，代码块里的不动 */
  function recolor(text, swap) {
    if (!text.includes(']{')) return text;
    const lines = text.split('\n');
    return blocks(lines)
      .map(({ kind, lead }, i) => (kind === 'code' || kind === 'fence' ? lines[i] : lines[i].slice(0, lead) + swapHues(lines[i].slice(lead), swap)))
      .join('\n');
  }

  /** 导出用：[字]{红} 别的软件不认，换成它们多半认得的 <font> */
  const toHtml = (text) => recolor(text, (hue) => [`<font color="${hue}">`, '</font>']);
  /** 导出去的又贴回来，换回自己的写法 */
  const fromHtml = (text) => text.replace(/<font color="?(red|green|blue)"?>((?:(?!<\/?font\b)[^\n])+)<\/font>/g, (_, hue, words) => `[${words}]{${HUE_NAMES[hue]}}`);
  /** 褪掉颜色，别的记号留着 */
  const bleach = (text) => recolor(text, () => ['', '']);

  /** 去掉所有记号只留字，给页名和转待办用；urls 为真时链接后面带上地址 */
  function clean(text, urls = false) {
    const lines = text.split('\n');
    return blocks(lines)
      .map((b, i) => {
        if (b.kind === 'hr' || b.kind === 'fence') return '';
        if (b.kind === 'code') return lines[i];
        const body = lines[i].slice(b.lead);
        const cuts = inline(body).flatMap((s) => s.marks.map(([a, z], k) => [a, z, urls && s.type === 'link' && k === 1 ? ` ${s.url}` : '']));
        let out = '';
        let at = 0;
        for (const [a, z, put] of cuts.sort((x, y) => x[0] - y[0])) {
          out += body.slice(at, a) + put;
          at = z;
        }
        return out + body.slice(at);
      })
      .join('\n');
  }

  const api = { blocks, inline, cells, wrap, link, clean, tint, toHtml, fromHtml, bleach };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotNoteMark = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
