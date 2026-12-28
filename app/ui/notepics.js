/**
 * 记事本里的图怎么变成文字、文字怎么变回图，还有摆放要算的几样数。
 *
 * 图平时不在正文里，只在复制和导出时按位置插成 Markdown 链接。这里全是纯函数，
 * 图长什么样、怎么拖在 notelayer.js。
 */
(function (root) {
  'use strict';

  const M = typeof module !== 'undefined' && module.exports ? require('./notemark.js') : root.TodotNoteMark;

  const GAP = 6; // 图上下各留一点，不贴着字
  const MIN = 24; // 再小就抓不住了

  // ---- 复制、导出 ----

  const link = ({ name, url }) => `![${String(name || '图').replace(/\s+/g, ' ').replace(/[\\[\]]/g, '\\$&')}](${url})`;

  /** 高低差不多的算一排，写在同一行，从左到右 */
  function rows(items) {
    const out = [];
    for (const it of [...items].sort((a, b) => a.top - b.top)) {
      const row = out[out.length - 1];
      if (row && it.top - row.top < 12) row.items.push(it);
      else out.push({ top: it.top, at: it.at, items: [it] });
    }
    return out.map(({ at, items: its }) => ({ at, text: its.sort((a, b) => a.x - b.x).map(link).join(' ') }));
  }

  /** 只有图的时候 */
  const links = (items) => rows(items).map((row) => row.text).join('\n\n');

  /**
   * 正文的 [from, to) 这一段，把图按位置插进去，各自成段。
   * 每张图 { at, until, top, x, name, url }：at 是排在第几行前面，图盖住的行到 until 为止。
   * 从 at 起连着盖住的空行是给图腾的地方，换成链接就不要了；摆在字旁边的，空行照旧。
   */
  function compose(text, items, from = 0, to = text.length) {
    if (!items.length) return text.slice(from, to);
    const lines = text.split('\n');
    const blocks = M.blocks(lines);
    const lineOf = (pos) => text.slice(0, pos).split('\n').length - 1;
    const [first, last] = [lineOf(from), lineOf(to)];

    const spare = new Set();
    for (const it of items) {
      for (let i = it.at; i < Math.min(it.until, lines.length) && !lines[i].trim() && !blocks[i].group; i += 1) spare.add(i);
    }
    const before = new Map(); // 第几行前面放什么
    for (const row of rows(items)) {
      let { at } = row;
      const g = at > 0 && at < lines.length ? blocks[at].group : null;
      if (g && g === blocks[at - 1].group) at = g.to + 1; // 表格、代码不从中间拆开
      at = Math.max(first, Math.min(at, last + 1));
      before.set(at, [...(before.get(at) || []), indentAt(lines, blocks, at) + row.text]);
    }

    const out = [];
    let start = 0;
    let after = false; // 上一行是图，跟后面的字隔开一行
    for (let i = 0; i <= last + 1; i += 1) {
      for (const pic of before.get(i) || []) {
        if (out.length && out[out.length - 1].trim()) out.push('');
        out.push(pic);
        after = true;
      }
      if (i > last) break;
      if (i >= first && !spare.has(i)) {
        const line = lines[i].slice(Math.max(0, from - start), Math.max(0, to - start));
        if (after && line.trim()) out.push('');
        out.push(line);
        after = false;
      }
      start += lines[i].length + 1;
    }
    return out.join('\n');
  }

  /** 夹在列表中间的图跟着上一条缩进，不然后面的编号会从头数 */
  function indentAt(lines, blocks, at) {
    let a = at - 1;
    while (a >= 0 && !lines[a].trim()) a -= 1;
    let b = at;
    while (b < lines.length && !lines[b].trim()) b += 1;
    if (a < 0 || b >= lines.length || blocks[b].kind !== 'list') return '';
    const { kind, it } = blocks[a];
    if (kind === 'list') return it.indent + ' '.repeat(it.inner);
    return kind === 'p' ? /^\s*/.exec(lines[a])[0] : '';
  }

  // ---- 贴回来 ----

  const OWN = /!\[(?:\\.|[^\]\\])*\]\(file:\/\/[^)\s]*\/note_images\/([\w-]+\.\w+)\)/g;

  /** 贴进来的字里有没有自己复制出去的图。有就拆成 { text } 和 { files } 几段，没有返回 null */
  function pull(text) {
    const parts = [];
    let found = false;
    for (const line of text.replace(/\r\n?/g, '\n').split('\n')) {
      const files = [...line.matchAll(OWN)].map((m) => m[1]);
      const last = parts[parts.length - 1];
      if (files.length && !line.replace(OWN, '').trim()) {
        parts.push({ files, text: line });
        found = true;
      } else if (last && !last.files) last.text += `\n${line}`;
      else parts.push({ text: line });
    }
    if (!found) return null;
    // 链接上下各空的那一行是复制时加的
    parts.forEach((p, i) => {
      if (p.files) return;
      if (parts[i + 1]) p.text = p.text.replace(/(^|\n)$/, '');
      if (parts[i - 1]) p.text = p.text.replace(/^(\n|$)/, '');
    });
    return parts.filter((p) => p.files || p.text);
  }

  // ---- 摆放 ----

  /** 刚放进来多宽：原来多大就多大，不超过一栏宽，也别高过大半屏 */
  const firstWidth = (picW, picH, room, tall) => Math.round(Math.max(MIN, Math.min(picW, room, (tall * picW) / picH)));

  /** 给图腾几行 */
  const rowsFor = (height, lineHeight) => Math.max(1, Math.ceil((height + GAP * 2) / lineHeight));

  /**
   * 拽一个角：对角不动，长宽按比例。box 是 { x, top, width, height }，corner 是 nw / ne / sw / se，
   * lim 是 { left, right, top, width }，最宽到哪儿、最左最上到哪儿
   */
  function resize(box, corner, dx, dy, lim) {
    const ratio = box.height / box.width;
    const east = corner[1] === 'e';
    const south = corner[0] === 's';
    const byX = east ? dx : -dx;
    const byY = (south ? dy : -dy) / ratio;
    let max = Math.min(lim.width, east ? lim.right - box.x : box.x + box.width - lim.left);
    if (!south) max = Math.min(max, (box.top + box.height - lim.top) / ratio);
    const width = Math.max(MIN, Math.min(max, box.width + (Math.abs(byX) > Math.abs(byY) ? byX : byY)));
    return {
      width,
      height: width * ratio,
      x: east ? box.x : box.x + box.width - width,
      top: south ? box.top : box.top + box.height - width * ratio
    };
  }

  const api = { GAP, link, links, compose, pull, firstWidth, rowsFor, resize };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotNotePics = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
