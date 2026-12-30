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

  /** [字](地址) 或 ![字](地址)；从 i 开始认，认不出返回 null */
  function linkAt(text, i) {
    const open = text[i] === '!' ? i + 1 : i;
    let depth = 0;
    let mid = -1;
    for (let k = open; k < text.length; k += 1) {
      if (text[k] === '\\') k += 1;
      else if (text[k] === '[') depth += 1;
      else if (text[k] === ']' && (depth -= 1) === 0) {
        mid = k;
        break;
      }
    }
    if (mid < 0 || text[mid + 1] !== '(') return null;
    let end = -1;
    depth = 0;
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
   * 一行正文里的格式：[{ type, from, to, marks, url }]，marks 是平时藏起来的记号。
   * type：strong / em / strike / mark / code / link / escape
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
          add('link', l.from, l.to, [[l.from, l.label[0]], [l.label[1], l.to]], l.url);
          out.push(...inline(text.slice(...l.label), base + l.label[0]).filter((s) => s.type !== 'link'));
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

  // ---- 没打记号也看得出来的：小标题、还没定的地方、领头的词。只影响颜色，不改字 ----

  const TITLE_MAX = 18;
  const TITLE_END = /[。，；！？…、：,.;:!?】）)]$/;
  const BODY_MIN = 14; // 一行里有这么多个汉字宽（字母算半个），不带标点也算成句的话
  const OPEN = /【[^【】\n]*】|[（(](?:估|预估|估计|估算|暂定|未定|待[^（）()\n]{0,6})[）)]|\b(?:TODO|TBD)\b|待(?:定|确认|补充?)(?![\u4e00-\u9fa5])/g;
  const NOT_OPEN = /[等招期接对看]/; // “等待确认”“招待”里的待，不是还没定
  const LABEL = /^([^\s：:，。,.【】（）()“”"'`*]+(?: [^\s：:，。,.【】（）()“”"'`*]+)?)(?:：|:(?= ))/;
  const LABEL_MAX = 9;

  /**
   * 没打 # 的小标题，返回行号。要同时满足：上面空一行（或就是第一行）、自己一短行、
   * 末尾没标点、底下跟着像样的正文。大标题下面紧跟一个小标题，两个都算；
   * 连着三条以上的短行多半是随手记的清单，不算。
   * 像样的正文：列表、引用这类，或者有一行成句的话。底下只敲了一两个字的不算，
   * 不然随手打个 a，上面那行就莫名其妙变了色。
   *
   * 看灯的老头也不识字。船上递下来的信，他只看模样：上头空着一截、自己占一行、
   * 末了没点句号的，准是个开头，拿青笔描一道。底下要是只划拉了一两个字，那是在试笔，不描。
   * 描错过几回。信还是那封信，一个字没动。
   */
  function titles(lines, bs) {
    const like = (i) => {
      const line = lines[i];
      const t = line.trim();
      return bs[i].kind === 'p' && t.length > 0 && t.length <= TITLE_MAX && !/^[\s\u3000【]/.test(line) && !TITLE_END.test(t) && (i === 0 || !lines[i - 1].trim());
    };
    const solid = (i) => {
      const t = lines[i].trim();
      const width = t.length - (t.match(/[\x00-\xff]/g) || []).length / 2;
      return bs[i].kind !== 'p' || t[0] === '【' || width > BODY_MIN || (width >= 6 && /[，。；！？…]/.test(t));
    };
    /** 从这行起，到下一个空行为止，有没有一行像样的 */
    const backed = (i) => {
      for (let j = i; j < lines.length && lines[j].trim(); j += 1) if (solid(j)) return true;
      return false;
    };
    const out = [];
    let run = []; // 一路攒着挨在一起的短行，碰到正文再结账
    for (let i = 0; i < lines.length; i += 1) {
      if (!lines[i].trim()) continue;
      if (like(i)) {
        run.push(i);
        continue;
      }
      if (run.length && run.length <= 2 && backed(i)) out.push(...run);
      run = [];
    }
    return out;
  }

  /**
   * 一行正文里值得看一眼的几段：[{ type, from, to }]，按位置排好，互不重叠。
   * open 还没定的（【空着的】、（估）、待确认），label 冒号前领头的词。
   * 标题行 head 传 false：不认领头的词，光秃秃的“待补充”是标题自己的名字，也不算，只认带括号的。
   *
   * 有些信里留着空框。老头用黄笔圈上，等写信的人回来补。
   * 圈得最早的那封一直压在灯座底下，后来有人念给他听，是他年轻时候托人代写的。
   * 空着的那个框，是收信人的名字。
   */
  function tints(text, base = 0, head = true) {
    const out = [];
    const put = (type, from, to) => out.push({ type, from: from + base, to: to + base });
    const l = head && LABEL.exec(text);
    if (l && l[1].length <= LABEL_MAX && !/^[\d ]+$/.test(l[1])) put('label', 0, l[1].length); // “12：30”是钟点
    for (const m of text.matchAll(OPEN)) {
      const bare = !/[【（(]/.test(m[0][0]);
      if (bare && (!head || NOT_OPEN.test(text[m.index - 1] || ''))) continue;
      put('open', m.index, m.index + m[0].length);
    }
    return out.filter((t, i) => !i || t.from >= out[i - 1].to);
  }

  const api = { blocks, inline, cells, wrap, link, clean, titles, tints };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotNoteMark = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
