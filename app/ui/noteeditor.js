/**
 * 记事本的编辑器：边写边渲染。存的始终是 Markdown 原文，这里只管把它画成排好的样子。
 *
 * 记号平时藏着，光标碰到哪一处，哪一处才露出来：标题、引用看整行，粗体、链接看那几个字，
 * 列表的点和方框看行首，表格和代码围栏看整段。按着鼠标选字时先不变，免得字在手底下跳。
 *
 * 内核是 CodeMirror 6（vendor/）；认 Markdown 在 notemark.js，列表的手感在 notetext.js，
 * 代码块里认关键字、字符串在 codetint.js，摆着的图在 notelayer.js。
 */
(function (root) {
  'use strict';

  const {
    EditorState, EditorSelection, StateField, StateEffect, Compartment, Prec, findClusterBreak,
    EditorView, Decoration, WidgetType, ViewPlugin, placeholder, drawSelection
  } = root.CodeMirror;
  const T = root.TodotNoteText;
  const M = root.TodotNoteMark;
  const P = root.TodotNotePics;
  const L = root.TodotNoteLayer;
  const C = root.TodotCodeTint;

  // ---- 状态 ----

  /** focus 在不在写；hold 是按下鼠标那一刻露着的范围，松手前一直用它 */
  const setUi = StateEffect.define();
  const ui = StateField.define({
    create: () => ({ focus: false, hold: null }),
    update: (value, tr) => tr.effects.reduce((v, e) => (e.is(setUi) ? { ...v, ...e.value } : v), value)
  });
  const split = (state) => {
    const text = state.doc.toString().split('\n');
    const all = M.blocks(text);
    for (const i of M.titles(text, all)) all[i].title = true;
    return all;
  };
  const blockField = StateField.define({
    create: split,
    update: (value, tr) => (tr.docChanged ? split(tr.state) : value)
  });

  const NOWHERE = { from: -1, to: -1 };
  /** 光标此刻碰着哪儿；没在写就哪儿也没碰 */
  function caretOf(state) {
    const { focus, hold } = state.field(ui);
    if (hold) return hold;
    const { from, to } = state.selection.main;
    return focus ? { from, to } : NOWHERE;
  }
  const touches = (at, from, to) => at.from <= to && at.to >= from;
  /** 整段的东西（表格、代码）被一把扫过去时不露，只有落在里面才露 */
  const inside = (at, from, to) => touches(at, from, to) && !(at.from < from && at.to > to);

  // ---- 画出来的小件 ----

  const CLASS = { strong: 'nm-strong', em: 'nm-em', strike: 'nm-strike', mark: 'nm-hl', code: 'nm-code', link: 'nm-link', escape: '' };

  /** 把一段行内 Markdown 画成普通节点，记号去掉；表格的格子里用 */
  function paint(host, text) {
    const spans = M.inline(text);
    const hidden = spans.flatMap((s) => s.marks);
    const edges = [...new Set([0, text.length, ...spans.flatMap((s) => [s.from, s.to]), ...hidden.flat()])].sort((a, b) => a - b);
    for (let i = 0; i + 1 < edges.length; i += 1) {
      const [a, b] = [edges[i], edges[i + 1]];
      if (hidden.some(([x, y]) => x <= a && y >= b)) continue;
      const over = spans.filter((s) => s.from <= a && s.to >= b);
      const node = host.appendChild(document.createElement('span'));
      node.className = over.map((s) => CLASS[s.type]).join(' ');
      node.textContent = text.slice(a, b);
      const link = over.find((s) => s.type === 'link');
      if (link) node.dataset.url = link.url;
    }
  }

  /** 列表行首：缩进、点或编号、方框合成一件 */
  class Lead extends WidgetType {
    constructor(it, depth) {
      super();
      this.it = it;
      this.depth = depth;
      this.text = it.kind === 'number' ? `${it.open}${it.num}${it.close}` : '';
    }

    eq(o) {
      return o.depth === this.depth && o.text === this.text && o.it.box === this.it.box;
    }

    toDOM() {
      const node = document.createElement('span');
      node.className = 'nm-lead';
      const { box } = this.it;
      if (this.text) {
        const num = node.appendChild(document.createElement('span'));
        num.className = 'nm-num';
        num.textContent = this.text;
      }
      if (box) {
        const b = node.appendChild(document.createElement('span'));
        b.className = `nm-box${box === 'x' ? ' is-on' : ''}`;
        b.setAttribute('role', 'checkbox');
        b.setAttribute('aria-checked', String(box === 'x'));
      } else if (!this.text) {
        node.appendChild(document.createElement('i')).className = `nm-dot is-${this.depth % 3}`;
      }
      return node;
    }

    ignoreEvent() {
      return false;
    }
  }

  class Rule extends WidgetType {
    eq() {
      return true;
    }

    toDOM() {
      const node = document.createElement('span');
      node.className = 'nm-rule';
      return node;
    }

    ignoreEvent() {
      return false;
    }
  }

  class Lang extends WidgetType {
    constructor(name) {
      super();
      this.name = name;
    }

    eq(o) {
      return o.name === this.name;
    }

    toDOM() {
      const node = document.createElement('span');
      node.className = 'nm-lang';
      node.textContent = this.name;
      return node;
    }

    ignoreEvent() {
      return false;
    }
  }

  class Table extends WidgetType {
    constructor(lines, align) {
      super();
      this.lines = lines;
      this.align = align;
      this.key = lines.join('\n');
    }

    eq(o) {
      return o.key === this.key;
    }

    get estimatedHeight() {
      return (this.lines.length - 1) * 30 + 12;
    }

    toDOM(view) {
      const box = document.createElement('div');
      box.className = 'nm-table';
      const table = box.appendChild(document.createElement('table'));
      let at = 0;
      this.lines.forEach((line, i) => {
        if (i !== 1) {
          const row = table.appendChild(document.createElement('tr'));
          const cells = M.cells(line);
          this.align.forEach((align, k) => {
            const cell = row.appendChild(document.createElement(i ? 'td' : 'th'));
            const { from, to } = cells[k] || { from: line.length, to: line.length };
            cell.dataset.at = at + to;
            if (align) cell.style.textAlign = align;
            paint(cell, line.slice(from, to));
          });
        }
        at += line.length + 1;
      });
      // 点哪一格，光标就落进原文的哪一格
      box.addEventListener('mousedown', (e) => {
        if (e.button) return;
        const link = e.target.closest('[data-url]');
        const cell = e.target.closest('[data-at]');
        e.preventDefault();
        if (link) return;
        view.dispatch({ selection: { anchor: view.posAtDOM(box) + Number(cell ? cell.dataset.at : 0) }, scrollIntoView: true });
        view.focus();
      });
      return box;
    }

    ignoreEvent(e) {
      return e.type !== 'click';
    }
  }

  // ---- 从原文到画面 ----

  const hide = Decoration.replace({});
  const raw = Decoration.mark({ class: 'nm-raw' }); // 露出来的记号，淡一些
  const styles = {};
  const style = (cls) => (styles[cls] ||= Decoration.mark({ class: cls }));
  const lines = {};
  const lineStyle = (cls, vars = '') => (lines[cls + vars] ||= Decoration.line({ attributes: { class: cls, ...(vars && { style: vars }) } }));

  /**
   * 一段代码每行该上的颜色。只有露在窗口里的代码块才来要，没改过的直接翻旧账：
   * 在别处打字时，不必每敲一下就把整段代码重认一遍。
   *
   * 点过的货，栈房都记在本子上。同样一船再来，翻到那页，照着放行，不用重点。
   * 本子只有八页，写满了撕最早的一页。有天夜里来了一船，跟本子上记的分毫不差，他抬手就放了。
   * 天亮才想起来，那条船去年就沉了。
   */
  const PAGES = 8;
  const book = new Map();
  function paintOf(state, g) {
    if (g.paint) return g.paint;
    const rows = [];
    for (let n = g.from + 2; n <= (g.closed ? g.to : g.to + 1); n += 1) rows.push(state.doc.line(n).text); // 掐掉头尾两道围栏
    const key = `${g.lang}\n${rows.join('\n')}`;
    const paint = book.get(key) || C.paint(rows, g.lang);
    book.delete(key); // 重新放到最后，常用的留得久
    book.set(key, paint);
    if (book.size > PAGES) book.delete(book.keys().next().value);
    g.paint = paint;
    return paint;
  }

  function decorate(view) {
    const { state } = view;
    const all = state.field(blockField);
    const at = caretOf(state);
    const out = [];
    const range = (deco, from, to) => {
      if (to > from) out.push(deco.range(from, to));
    };
    const touchedGroup = (g) => inside(at, state.doc.line(g.from + 1).from, state.doc.line(g.to + 1).to);

    const seen = new Set();
    for (const part of view.visibleRanges) {
      for (let line = state.doc.lineAt(part.from); ; line = state.doc.line(line.number + 1)) {
        if (!seen.has(line.number)) {
          seen.add(line.number);
          drawLine(line, all[line.number - 1]);
        }
        if (line.to >= part.to || line.number === state.doc.lines) break;
      }
    }

    function drawLine(line, b) {
      const start = line.from;
      const body = start + b.lead;
      const here = touches(at, start, line.to);
      if (b.kind === 'table') {
        out.push(lineStyle('nm-mono').range(start));
        return;
      }
      if (b.kind === 'fence' || b.kind === 'code') {
        const { group: g } = b;
        const n = line.number - 1;
        out.push(lineStyle(`nm-pre${n === g.from ? ' is-top' : ''}${n === g.to ? ' is-end' : ''}`).range(start));
        if (b.kind === 'code') {
          for (const t of paintOf(state, g)[n - g.from - 1] || []) range(style(`nc-${t.type}`), start + t.from, start + t.to);
          return;
        }
        if (touchedGroup(g)) range(raw, start, line.to);
        else if (b.open && g.lang) range(Decoration.replace({ widget: new Lang(g.lang) }), start, line.to);
        else range(hide, start, line.to);
        return;
      }
      if (b.kind === 'hr') {
        if (here) range(raw, start, line.to);
        else range(Decoration.replace({ widget: new Rule() }), start, line.to);
        return;
      }
      if (b.kind === 'h') {
        out.push(lineStyle(`nm-h is-h${b.level}`).range(start));
        range(here ? raw : hide, start, body);
      } else if (b.kind === 'quote') {
        out.push(lineStyle('nm-quote', `--deep: ${Math.min(b.depth, 4)}`).range(start));
        range(here ? raw : hide, start, body);
      } else if (b.kind === 'list') {
        const { it } = b;
        out.push(lineStyle(`nm-li${it.kind === 'number' ? ' is-num' : ''}${it.box === 'x' ? ' is-done' : ''}`, `--deep: ${Math.min(b.depth, 6)}`).range(start));
        // 光标正好停在正文开头不算碰着，不然刚起一行，点就变回减号了
        const edit = at.from === at.to && at.from >= start && at.from < body;
        if (edit) {
          range(style('nm-lead'), start, body);
          range(raw, start, body);
        } else range(Decoration.replace({ widget: new Lead(it, b.depth) }), start, body);
      }

      const oneLine = at.from >= start && at.to <= line.to; // 选了好几行时都不露
      const text = line.text.slice(b.lead);
      const spans = M.inline(text, body);

      // 上色：没打 # 的小标题、还没定的地方、领头的词。勾掉的不用再提醒，代码和链接里的不算
      if (b.title) out.push(lineStyle('nm-title').range(start));
      if (!(b.it && b.it.box === 'x')) {
        for (const t of M.tints(text, body, !b.title && b.kind !== 'h')) {
          if (!spans.some((s) => (s.type === 'link' || s.type === 'code') && s.from < t.to && s.to > t.from)) range(style(`nm-${t.type}`), t.from, t.to);
        }
      }
      for (const s of spans) {
        const show = oneLine && touches(at, s.from, s.to);
        if (s.type === 'link') {
          range(Decoration.mark({ class: `nm-link${show ? ' is-open' : ''}`, attributes: { 'data-url': s.url, title: `${show ? 'Ctrl / ⌘ 点击' : '点一下'}打开 ${s.url}` } }), s.from, s.to);
        } else if (CLASS[s.type]) range(style(CLASS[s.type]), s.from, s.to);
        for (const [a, z] of s.marks) range(show ? raw : hide, a, z);
      }
    }
    return Decoration.set(out, true);
  }

  const live = ViewPlugin.fromClass(class {
    constructor(view) {
      this.decorations = decorate(view);
      this.stale = false;
    }

    update(u) {
      const changed = u.docChanged || u.viewportChanged || u.selectionSet || u.startState.field(ui) !== u.state.field(ui);
      if (!changed && !this.stale) return;
      // 输入法拼到一半时别动它周围的节点，等上屏再重画
      if (u.view.composing) {
        this.decorations = this.decorations.map(u.changes);
        this.stale = true;
        return;
      }
      this.decorations = decorate(u.view);
      this.stale = false;
    }
  }, { decorations: (v) => v.decorations });

  /** 表格占好几行，得整块换掉，只能从状态里给 */
  const tables = EditorView.decorations.compute(['doc', 'selection', ui, blockField], (state) => {
    const at = caretOf(state);
    const out = [];
    let last = null;
    for (const { group: g } of state.field(blockField)) {
      if (!g || g === last || g.type !== 'table') continue;
      last = g;
      const from = state.doc.line(g.from + 1).from;
      const { to } = state.doc.line(g.to + 1);
      if (inside(at, from, to)) continue;
      out.push(Decoration.replace({ widget: new Table(state.sliceDoc(from, to).split('\n'), g.align), block: true }).range(from, to));
    }
    return Decoration.set(out);
  });

  // ---- 接到页面上 ----

  /** 每一行从第几个字开始 */
  function lineStarts(text) {
    const out = [0];
    for (let i = text.indexOf('\n'); i >= 0; i = text.indexOf('\n', i + 1)) out.push(i + 1);
    return out;
  }

  /**
   * 返回的东西用起来跟原来的 textarea 差不多：value、selectionStart、focus() 都在。
   * open(页号, 正文, 图, 位置) 换页；place() 记下眼下的光标和滚动位置，换回来时还给 open。
   *
   * pics 管图的几件外头的事：load(图) 取来看、onView(图) 看大图、onMenu(图, 坐标) 右键、
   * onFiles(文件, 坐标, 贴进来的吗) 收进来几个文件、adopt(文件名) 认领贴回来的图、
   * copy({ text } 或 { pic }) 放进剪贴板，成了返回 true。
   */
  function create(host, { onInput, onBlur, onOpen, pics }) {
    const pages = new Map(); // 每页各记各的撤销
    let history = null;
    let hint = '';
    let ours = false; // 正在放自己算好的改动，别再记一遍
    let composing = 0;
    let pressed = null; // 按下鼠标之前，光标在哪、在不在写
    const hintBox = new Compartment();
    const layer = L.create({
      load: pics.load,
      onView: pics.onView,
      onMenu: pics.onMenu,
      commit: (list, picked) => step({ effects: [L.setPics.of(list), L.setPicked.of(picked)] })
    });

    const read = (state = view.state) => {
      const { from, to } = state.selection.main;
      return { text: state.doc.toString(), start: from, end: to, pics: state.field(L.field).list };
    };

    /** 自己拼好的一步：发出去，记进撤销 */
    function step(spec) {
      const { from, to } = view.state.selection.main;
      history.caret(from, to);
      ours = true;
      view.dispatch(spec);
      ours = false;
      history.push(read());
      return true;
    }

    /**
     * 整篇换过之后，图该跟着哪一行。改动是从光标那儿起的：上面的行不动，下面的行跟着增减走。
     * （照变了的那一截去对不行：回车会把后面的编号全改一遍，那一截就成了一大片）
     */
    function carry(next) {
      const { list } = view.state.field(L.field);
      const { doc, selection: { main } } = view.state;
      if (!list.length) return list;
      const starts = lineStarts(next.text);
      const more = starts.length - doc.lines;
      const [a, z] = [doc.lineAt(main.from), doc.lineAt(main.to)];
      return list.map((p) => {
        let { number: n } = doc.lineAt(p.pos);
        if (more && n > z.number) n += more;
        else if (more > 0 && n === a.number && main.to === a.from && a.length) n += more; // 在行首回车，字和图一起往下
        else if (more && n > a.number) n = a.number;
        const pos = starts[Math.max(0, Math.min(n - 1, starts.length - 1))];
        return pos === p.pos ? p : { ...p, pos };
      });
    }

    /** 换成 next：只动变了的那一截，外面的记号和滚动位置才稳 */
    function put(next, scroll = true, gone = []) {
      const old = view.state.doc.toString();
      let list = next.pics || carry(next).filter((p) => !gone.includes(p.id));
      const { list: was } = view.state.field(L.field);
      if (list.length === was.length && list.every((p, i) => p === was[i])) list = was;
      const max = Math.min(old.length, next.text.length);
      let a = 0;
      while (a < max && old[a] === next.text[a]) a += 1;
      let b = 0;
      while (b < max - a && old[old.length - 1 - b] === next.text[next.text.length - 1 - b]) b += 1;
      ours = true;
      view.dispatch({
        changes: { from: a, to: old.length - b, insert: next.text.slice(a, next.text.length - b) },
        selection: { anchor: next.start, head: next.end },
        effects: L.setPics.of(list),
        scrollIntoView: scroll
      });
      ours = false;
    }

    /** next 不带 pics 就让图跟着各自那一行走；gone 是跟着选中的字一起换掉的几张 */
    function change(next, scroll, gone) {
      if (!next) return false;
      const { from, to } = view.state.selection.main;
      history.caret(from, to);
      put(next, scroll, gone);
      history.push(read());
      return true;
    }

    function travel(back) {
      const to = history.step(back);
      if (to) put(to);
      return true;
    }

    /** 行首方框打勾，光标不跟过去 */
    function tick(pos) {
      const s = read();
      const line = view.state.doc.lineAt(pos);
      const it = T.parse(line.text);
      if (!it || !it.box) return;
      const x = line.from + it.pad + it.inner + 1;
      change({ text: s.text.slice(0, x) + (it.box === 'x' ? ' ' : 'x') + s.text.slice(x + 1), start: s.start, end: s.end }, false);
    }

    const inCode = (pos) => {
      const b = view.state.field(blockField)[view.state.doc.lineAt(pos).number - 1];
      return b.group && b.group.type === 'code' ? b : null;
    };

    function insert(text) {
      const s = read();
      const at = s.start + text.length;
      return change({ text: s.text.slice(0, s.start) + text + s.text.slice(s.end), start: at, end: at }, true, s.start < s.end ? layer.chosen() : []);
    }

    // ---- 图 ----

    const without = (ids) => layer.list.filter((p) => !ids.includes(p.id));
    const drop = (ids) => step({ effects: L.setPics.of(without(ids)) });
    const height = (p) => (p.width * p.picH) / p.picW;
    const fit = (p) => ({ ...p, width: Math.min(p.width || Infinity, P.firstWidth(p.picW, p.picH, layer.room, Math.max(180, view.scrollDOM.clientHeight * 0.6))) });

    /**
     * 新图放进来。有坐标就摆在放手的地方，不动正文；没有就排在光标那行下面，
     * 空出几行给它，光标落到图下面接着写。
     */
    function addPics(added, point) {
      const picked = added.map((p) => p.id);
      if (point) {
        const { x, top } = layer.spot(point);
        const list = added.map(fit).map((p, i) => layer.anchor(p, {
          x: Math.max(0, Math.min(x - p.width / 2, layer.room - p.width)) + i * 14,
          top: Math.max(0, top - Math.min(height(p) / 2, 60)) + i * 14,
          width: p.width
        }));
        return step({ effects: [L.setPics.of([...layer.list, ...list]), L.setPicked.of(picked)] });
      }
      const { doc, selection } = view.state;
      const line = doc.lineAt(selection.main.head);
      const { group } = view.state.field(blockField)[line.number - 1];
      const last = group ? doc.line(group.to + 1) : line; // 别插进表格和代码中间
      let text = group || last.text.trim() ? '\n' : '';
      const list = added.map(fit).map((p) => {
        const at = last.to + text.length;
        text += '\n'.repeat(P.rowsFor(height(p), view.defaultLineHeight));
        return { ...p, at };
      });
      return lay({ from: last.to, to: last.to, insert: text }, list, last.to + text.length);
    }

    /** 改正文，同时把图摆在改完以后的 at 那一行，上面留一点空 */
    function lay(changes, list, caret) {
      const { state } = view;
      const set = state.changes(changes);
      const doc = set.apply(state.doc);
      const kept = L.follow(layer.list, set, state.doc, doc);
      const laid = list.map(({ at, ...p }) => ({ ...p, pos: doc.lineAt(at).from, x: p.x || 0, dy: P.GAP }));
      return step({ changes: set, selection: { anchor: caret }, effects: L.setPics.of([...kept, ...laid]), scrollIntoView: true });
    }

    /** 贴回来的字里带着自己复制出去的图：认领得到的摆成图，认不到的留着链接 */
    async function pasteParts(parts, page) {
      const rows = [];
      for (const part of parts) {
        const found = part.files ? await Promise.all(part.files.map(pics.adopt)) : [];
        const ok = found.filter(Boolean).map(fit);
        if (part.files && ok.length === found.length) rows.push({ pics: ok });
        else rows.push({ text: part.text });
      }
      if (api.page !== page) return;
      const { from, to } = view.state.selection.main;
      const line = view.state.doc.lineAt(from);
      const lines = [];
      const list = [];
      const offset = () => from + lines.reduce((n, l) => n + l.length + 1, 0);
      if (rows[0].pics && view.state.sliceDoc(line.from, from).trim()) lines.push('');
      for (const row of rows) {
        if (!row.pics) {
          lines.push(...row.text.split('\n'));
          continue;
        }
        let shelf = []; // 并排放得下的一排
        const flush = () => {
          if (!shelf.length) return;
          list.push(...shelf.map((p) => ({ ...p, at: offset() })));
          lines.push(...Array(P.rowsFor(Math.max(...shelf.map(height)), view.defaultLineHeight)).fill(''));
          shelf = [];
        };
        for (const p of row.pics) {
          const end = shelf.length ? shelf[shelf.length - 1].x + shelf[shelf.length - 1].width + 8 : 0;
          if (end && end + p.width > layer.room) flush();
          shelf.push({ ...p, x: shelf.length ? end : 0 });
        }
        flush();
      }
      if (rows[rows.length - 1].pics) lines.push('');
      const text = lines.join('\n');
      lay({ from, to, insert: text }, list, from + text.length);
    }

    /** 选中的里有图：连字带图写成 Markdown */
    function pickedText(ids) {
      const { from, to } = view.state.selection.main;
      return from === to ? P.links(layer.items(ids)) : P.compose(read().text, layer.items(ids), from, to);
    }

    /** 删掉选中的，字和图都算 */
    function erase() {
      const ids = layer.chosen();
      const { from, to } = view.state.selection.main;
      if (from === to) return ids.length ? drop(ids) : false;
      view.dispatch({ changes: { from, to }, selection: { anchor: from }, scrollIntoView: true, userEvent: 'delete.selection' });
      return true;
    }

    /** 单独一张图复制的是图本身，不然是 Markdown */
    async function copy(cut) {
      const ids = layer.chosen();
      const { list } = layer;
      const one = view.state.selection.main.empty && ids.length === 1;
      const page = api.page;
      const done = await pics.copy(one ? { pic: list.find((p) => p.id === ids[0]) } : { text: pickedText(ids) });
      if (done && cut && api.page === page) erase();
    }

    function clip(e) {
      if (!e.clipboardData || view.state.selection.main.empty) return false;
      const ids = layer.chosen();
      if (!ids.length) return false; // 光有字，内核自己会
      e.clipboardData.setData('text/plain', pickedText(ids));
      if (e.type === 'cut') erase();
      return true;
    }

    function paste(e) {
      const data = e.clipboardData;
      if (!data) return false;
      const text = data.getData('text/plain');
      const parts = inCode(view.state.selection.main.from) ? null : P.pull(text);
      if (parts) {
        pasteParts(parts, api.page);
        return true;
      }
      const files = [...data.files];
      if (text.trim() || !(files.length || data.types.includes('Files') || !data.types.length)) return false;
      pics.onFiles(files, null, true);
      return true;
    }

    const carriesFiles = (e) => e.dataTransfer && e.dataTransfer.types.includes('Files');
    for (const type of ['dragenter', 'dragover', 'dragleave', 'drop']) {
      host.addEventListener(type, (e) => {
        if (!carriesFiles(e)) return;
        e.preventDefault();
        e.stopPropagation();
        host.classList.toggle('is-drop', type === 'dragover' || type === 'dragenter' || (type === 'dragleave' && host.contains(e.relatedTarget)));
        if (type === 'dragover') e.dataTransfer.dropEffect = 'copy';
        if (type === 'drop') pics.onFiles([...e.dataTransfer.files], { x: e.clientX, y: e.clientY }, false);
      }, true);
    }

    function enter() {
      const s = read();
      const line = view.state.doc.lineAt(s.start);
      const code = inCode(s.start);
      if (!code) return change(T.enter(s), true, s.start < s.end ? layer.chosen() : []) || insert('\n');
      const pad = /^[ \t]*/.exec(line.text)[0].slice(0, s.start - line.from);
      // 刚敲完 ``` 就回车：顺手把下半边围栏补上，省得后面的字全变成代码
      if (code.open && !code.group.closed && s.start === s.end && s.start === line.to) {
        const at = s.start + 1 + pad.length;
        return change({ text: `${s.text.slice(0, s.start)}\n${pad}\n${pad}${code.group.mark}${s.text.slice(s.start)}`, start: at, end: at });
      }
      return insert(`\n${pad}`);
    }

    // 光标和删除自己来：浏览器自带的那套，碰上藏起来的记号会一步跳过头
    function motion(key, e, mac) {
      const word = mac ? e.altKey : e.ctrlKey;
      const far = mac ? e.metaKey : false;
      const ahead = key === 'ArrowRight' || key === 'ArrowDown' || key === 'End' || key === 'Delete' || key === 'PageDown';
      const range = view.state.selection.main;
      switch (key) {
        case 'ArrowLeft':
        case 'ArrowRight':
          if (far) return view.moveToLineBoundary(range, ahead);
          if (word) return view.moveByGroup(range, ahead);
          if (!range.empty && !e.shiftKey) return EditorSelection.cursor(ahead ? range.to : range.from);
          return view.moveByChar(range, ahead);
        case 'ArrowUp':
        case 'ArrowDown': {
          if (far) return EditorSelection.cursor(ahead ? view.state.doc.length : 0);
          const to = view.moveVertically(range, ahead);
          return to.head === range.head ? view.moveToLineBoundary(range, ahead) : to;
        }
        case 'Home':
        case 'End':
          if (e.ctrlKey || e.metaKey) return EditorSelection.cursor(ahead ? view.state.doc.length : 0);
          return view.moveToLineBoundary(range, ahead);
        case 'PageUp':
        case 'PageDown':
          return view.moveVertically(range, ahead, Math.max(60, view.scrollDOM.clientHeight - 40));
        default:
          return null;
      }
    }

    function go(key, e, mac) {
      const to = motion(key, e, mac);
      if (!to) return false;
      const { anchor } = view.state.selection.main;
      const next = e.shiftKey ? EditorSelection.range(anchor, to.head, to.goalColumn) : EditorSelection.cursor(to.head, to.assoc, undefined, to.goalColumn);
      view.dispatch({ selection: next, scrollIntoView: true, userEvent: 'select' });
      return true;
    }

    function remove(ahead, e, mac) {
      const range = view.state.selection.main;
      const { doc } = view.state;
      let { from, to } = range;
      if (range.empty) {
        const line = doc.lineAt(from);
        let end;
        if (mac && e.metaKey) end = ahead ? line.to : line.from;
        else if (mac ? e.altKey : e.ctrlKey) end = view.moveByGroup(range, ahead).head;
        else {
          const col = findClusterBreak(line.text, from - line.from, ahead, false);
          end = col === from - line.from ? from : line.from + col;
        }
        if (end === from) end = Math.max(0, Math.min(doc.length, from + (ahead ? 1 : -1))); // 到头了，连上隔壁那行
        from = Math.min(from, end);
        to = Math.max(to, end);
      }
      if (from === to) return true;
      view.dispatch({ changes: { from, to }, selection: { anchor: from }, scrollIntoView: true, userEvent: ahead ? 'delete.forward' : 'delete.backward' });
      return true;
    }

    function keydown(e) {
      if (e.isComposing || e.keyCode === 229) return false; // 输入法正在选字
      const mac = /Mac/i.test(navigator.platform || '');
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && !e.altKey) {
        if (key === 'z' || (key === 'y' && e.ctrlKey)) return travel(key === 'z' && !e.shiftKey);
        if (e.shiftKey) {
          const kind = { Digit7: 'number', Digit8: 'bullet', Digit9: 'box' }[e.code];
          if (kind) return change(T.list(read(), kind));
          if (key === 'x') return change(M.wrap(read(), '~~'));
          if (key === 'h') return change(M.wrap(read(), '=='));
          if (e.key === 'Enter') return false; // 转待办，app.js 管
        } else if (!(mac && e.ctrlKey)) { // Mac 上 Ctrl+B、Ctrl+K 是系统自带的光标键
          if (key === 'b') return change(M.wrap(read(), '**'));
          if (key === 'i') return change(M.wrap(read(), '*'));
          if (key === 'e') return change(M.wrap(read(), '`'));
          if (key === 'k') return change(M.link(read()));
          if (key === 'a') {
            view.dispatch({ selection: { anchor: 0, head: view.state.doc.length }, effects: L.setPicked.of(layer.list.map((p) => p.id)), userEvent: 'select' });
            return true;
          }
          // 只点选了图、没选字的时候，系统觉得没东西可复制，不会来问
          if ((key === 'c' || key === 'x') && layer.picked.length && view.state.selection.main.empty) {
            copy(key === 'x');
            return true;
          }
        }
      }
      const plain = !mod && !e.altKey;
      if (layer.picked.length) {
        if (e.key === 'Backspace' || e.key === 'Delete') return erase();
        if (e.key === 'Escape') {
          e.stopPropagation(); // 只是不选了，别把整页关掉
          view.dispatch({ effects: L.setPicked.of([]) });
          return true;
        }
      }
      if (e.key === 'Enter' && !e.altKey) {
        if (mod) return change(T.check(read())) || true;
        return e.shiftKey ? insert('\n') : enter();
      }
      if (e.key === 'Tab' && plain) return change(T.indent(read(), e.shiftKey)) || true;
      if (e.key === 'Backspace' && plain && !e.shiftKey && !inCode(view.state.selection.main.from) && change(T.backspace(read()))) return true;
      if (e.key === 'Backspace') return remove(false, e, mac);
      if (e.key === 'Delete') return remove(true, e, mac);
      if (e.altKey && !mod && !e.shiftKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) return change(T.move(read(), e.key === 'ArrowUp' ? -1 : 1)) || true;
      return go(e.key, e, mac);
    }

    /** 按着鼠标的工夫，露着的保持原样，松手再变 */
    function hold() {
      const { from, to } = caretOf(view.state);
      pressed = { selection: view.state.selection, focus: view.hasFocus };
      host.classList.add('is-sweeping'); // 划过图的时候别让图挡着
      view.dispatch({ effects: setUi.of({ hold: { from, to } }) });
      const free = () => {
        window.removeEventListener('mouseup', free, true);
        window.removeEventListener('dragend', free, true);
        window.removeEventListener('blur', free);
        host.classList.remove('is-sweeping');
        setTimeout(() => view.dispatch({ effects: setUi.of({ hold: null }) }), 0);
      };
      window.addEventListener('mouseup', free, true);
      window.addEventListener('dragend', free, true);
      window.addEventListener('blur', free);
    }

    const settle = () => setTimeout(() => {
      if (!view.composing) view.dispatch({ effects: setUi.of({}) }); // 上屏了，把攒着的重画补上
    }, 60);

    const events = Prec.highest(EditorView.domEventHandlers({
      keydown: (e) => {
        const done = keydown(e);
        if (done) e.preventDefault();
        return done;
      },
      beforeinput: (e) => {
        // 从菜单点的撤销
        if (e.inputType !== 'historyUndo' && e.inputType !== 'historyRedo') return false;
        e.preventDefault();
        return travel(e.inputType === 'historyUndo');
      },
      mousedown: (e) => {
        if (e.button) return false;
        const box = e.target.closest && e.target.closest('.nm-box');
        if (box) {
          e.preventDefault();
          tick(view.posAtDOM(box));
          return true;
        }
        hold();
        return false;
      },
      click: (e) => {
        const link = e.target.closest && e.target.closest('[data-url]');
        if (!link || e.button || e.detail > 1) return false;
        if (link.classList.contains('is-open') ? !(e.ctrlKey || e.metaKey) : !view.state.selection.main.empty) return false;
        // 光标别跟着进去，不然链接当场散成原文
        if (pressed) {
          view.dispatch({ selection: pressed.selection });
          if (!pressed.focus) view.contentDOM.blur();
        }
        onOpen(link.dataset.url);
        return true;
      },
      copy: clip,
      cut: clip,
      paste,
      compositionstart: () => {
        const { from, to } = view.state.selection.main;
        history.caret(from, to);
        composing = Date.now();
        return false;
      },
      compositionend: () => {
        composing = 0;
        settle();
        return false;
      },
      focus: () => {
        setTimeout(syncFocus, 0);
        return false;
      },
      blur: () => {
        setTimeout(syncFocus, 0);
        onBlur();
        return false;
      }
    }));

    const PAIRS = { '*': '*', _: '_', '`': '`', '~': '~~', '=': '==' };
    /** 选中一段字再敲 * 或 `：是要套上去，不是要换掉 */
    const typed = EditorView.inputHandler.of((_view, from, to, text) => {
      if (!PAIRS[text] || from === to || inCode(from) || view.state.sliceDoc(from, to).includes('\n')) return false;
      const s = read();
      const mark = PAIRS[text];
      return change({ text: s.text.slice(0, from) + mark + s.text.slice(from, to) + mark + s.text.slice(to), start: from + mark.length, end: to + mark.length });
    });

    // 内核自带的焦点通知（focusChangeEffect）碰上紧跟着的点击会丢，自己对
    const syncFocus = () => {
      if (view.state.field(ui).focus !== view.hasFocus) view.dispatch({ effects: setUi.of({ focus: view.hasFocus }) });
    };

    const watch = EditorView.updateListener.of((u) => {
      if (u.state.field(ui).focus !== u.view.hasFocus) setTimeout(syncFocus, 0);
      if (!u.docChanged && u.startState.field(L.field).list === u.state.field(L.field).list) return;
      if (!ours) {
        const before = u.startState.selection.main;
        const kind = u.transactions.map((tr) => tr.annotation(root.CodeMirror.Transaction.userEvent)).find(Boolean) || '';
        const now = read(u.state);
        // 输入法从起笔到上屏算一步；连着打、连着删各算一步
        if (composing || kind.startsWith('input.type.compose')) history.push(now, `ime${composing}`, composing || Date.now());
        else {
          history.caret(before.from, before.to);
          history.push(now, kind === 'input.type' || kind.startsWith('delete') ? kind : null, Date.now());
        }
      }
      onInput();
    });

    const showHint = () => placeholder(() => {
      const node = document.createElement('span');
      node.className = 'nm-hint';
      node.textContent = hint;
      return node;
    });

    const fresh = (text, list, spot) => EditorState.create({
      doc: text,
      selection: spot ? { anchor: Math.min(spot.start, text.length), head: Math.min(spot.end, text.length) } : { anchor: text.length },
      extensions: [
        ui, blockField, live, tables, events, typed, watch, layer.setup(list),
        EditorView.lineWrapping,
        EditorView.contentAttributes.of({ 'aria-label': '记事本正文', spellcheck: 'false', autocorrect: 'off', autocapitalize: 'off' }),
        EditorState.tabSize.of(2),
        drawSelection({ cursorBlinkRate: 1100 }),
        hintBox.of(showHint())
      ]
    });

    const view = new EditorView({ parent: host, state: fresh('', []) });
    history = new T.History(read());

    /** 存的时候记第几行，用的时候记那一行在哪儿 */
    const toLines = (list) => list.map(({ pos, ...p }) => ({ ...p, line: view.state.doc.lineAt(pos).number - 1 }));
    const alike = (a, b) => a.length === b.length && a.every((p, i) => ['id', 'line', 'x', 'dy', 'width'].every((k) => p[k] === b[i][k]));

    const api = {
      view,
      page: null,
      get value() {
        return view.state.doc.toString();
      },
      /** 摆着的图，存起来的样子 */
      get images() {
        return toLines(layer.list);
      },
      /** 整页的 Markdown，图按位置写成链接 */
      get markdown() {
        return P.compose(read().text, layer.items());
      },
      /** 正显示的是不是这些 */
      holds: (content, images) => view.state.doc.toString() === content.replace(/\r\n?/g, '\n') && alike(toLines(layer.list), images),
      addPics,
      erase,
      copy,
      dropPic: (id) => drop([id]),
      get selectionStart() {
        return view.state.selection.main.from;
      },
      get selectionEnd() {
        return view.state.selection.main.to;
      },
      get focused() {
        return view.hasFocus;
      },
      get placeholder() {
        return hint;
      },
      set placeholder(text) {
        if (text === hint) return;
        hint = text;
        view.dispatch({ effects: hintBox.reconfigure(showHint()) });
      },
      focus: () => view.focus(),
      place() {
        return { start: this.selectionStart, end: this.selectionEnd, scroll: view.scrollSnapshot() };
      },
      open(page, content, images, spot) {
        const text = content.replace(/\r\n?/g, '\n');
        const kept = pages.get(page);
        const same = Boolean(kept) && kept.now.text === text;
        const starts = lineStarts(text);
        let list = images.map(({ line, ...p }) => ({ ...p, pos: starts[Math.max(0, Math.min(line, starts.length - 1))] }));
        const back = same && kept.now.pics.length === list.length && kept.now.pics.every((p, i) => ['id', 'pos', 'x', 'dy', 'width'].every((k) => p[k] === list[i][k]));
        if (back) list = kept.now.pics; // 撤销记录认的是同一个数组
        this.page = page;
        composing = 0;
        view.setState(fresh(text, list, spot));
        view.dispatch({ effects: [setUi.of({ focus: view.hasFocus }), spot && spot.scroll ? spot.scroll : EditorView.scrollIntoView(view.state.selection.main.head)] });
        history = back ? kept : new T.History(read());
        pages.set(page, history);
      }
    };
    return api;
  }

  root.TodotNoteEditor = { create };
})(globalThis);
