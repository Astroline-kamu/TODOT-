/**
 * 记事本里摆着的图：浮在正文上面的一层，拖、缩放、点选都在这儿。
 *
 * 每张图钉在某一行的行首（pos），记着离那一行左上角多远（x、dy）和摆多宽（width）。
 * 前面的字多了少了，它跟着自己那一行走；拖完放手，重新钉到最近的那一行。
 * x 从正文左边算起。这些都不写进正文，复制成 Markdown 的事在 notepics.js。
 */
(function (root) {
  'use strict';

  const { EditorState, StateField, StateEffect, ViewPlugin, EditorView } = root.CodeMirror;
  const P = root.TodotNotePics;

  const PAD = 15; // 正文离两边多远，和 .cm-line 的一样
  const OUT = 11; // 图最多往外伸出这么多，离窗口边还剩一点

  const setPics = StateEffect.define();
  const dropPics = StateEffect.define();
  const setPicked = StateEffect.define();

  /** 正文改了，图跟着自己那一行。行数没变就是哪行还是哪行，整段缩进、挪行时才不会跑 */
  function follow(list, changes, was, now) {
    const same = was.lines === now.lines;
    let moved = false;
    const next = list.map((p) => {
      const pos = same ? now.line(was.lineAt(p.pos).number).from : now.lineAt(changes.mapPos(p.pos, 1)).from;
      if (pos === p.pos) return p;
      moved = true;
      return { ...p, pos };
    });
    return moved ? next : list;
  }

  /** list 一页上的图，后面的压着前面的；picked 点选中的那几张 */
  const field = StateField.define({
    create: () => ({ list: [], picked: [] }),
    update(value, tr) {
      let { list, picked } = value;
      const effect = (type) => tr.effects.filter((e) => e.is(type)).pop();
      const [given, dropped, pick] = [effect(setPics), effect(dropPics), effect(setPicked)];
      if (dropped) list = list.filter((p) => !dropped.value.includes(p.id));
      if (given) list = given.value;
      else if (tr.docChanged && list.length) list = follow(list, tr.changes, tr.startState.doc, tr.newDoc);
      if (pick) picked = pick.value;
      else if ((tr.docChanged || tr.selection) && picked.length) picked = [];
      if (list !== value.list && picked.length) picked = picked.filter((id) => list.some((p) => p.id === id));
      return list === value.list && picked === value.picked ? value : { list, picked };
    }
  });

  /**
   * hooks：load(图) 给出能放进 <img> 的地址；onView(图) 看大图；onMenu(图, 坐标) 右键；
   * commit(新的一列图, 选中的) 记进撤销再存。
   */
  function create(hooks) {
    let view = null; // 换页时编辑器会把这一层拆了重建，始终指着眼下这个
    let layer = null;

    const pics = () => view.state.field(field);

    /** 眼下能用的宽度里，这张图实际画在哪儿 */
    function rect(p, live = layer.live) {
      const now = live && live[p.id];
      const width = now && now.width ? now.width : Math.min(p.width, layer.room);
      const x = now ? now.x : p.x;
      return {
        x: Math.max(-OUT, Math.min(x, layer.room + OUT - width)),
        top: now ? now.top : view.lineBlockAt(p.pos).top + p.dy,
        width,
        height: (width * p.picH) / p.picW
      };
    }

    /** 放在 x、top 的图该钉在哪一行 */
    function anchor(p, { x, top, width }) {
      const block = view.lineBlockAtHeight(top);
      const round = (n) => Math.round(n * 10) / 10;
      return { ...p, pos: view.state.doc.lineAt(block.from).from, x: round(x), dy: round(top - block.top), width: round(width) };
    }

    /** 点选这几张。先前选中的字放掉，不然一按删除连字也没了 */
    const pick = (ids) => view.dispatch({ selection: { anchor: view.state.selection.main.head }, effects: setPicked.of(ids) });

    /** 选中的：点选的，加上被选中的那段字整个圈住的 */
    function chosen() {
      const { list, picked } = pics();
      const { from, to } = view.state.selection.main;
      if (from === to || !list.length) return picked;
      const all = from === 0 && to === view.state.doc.length;
      const [top, bottom] = [view.lineBlockAt(from).top, view.lineBlockAt(to).bottom];
      const within = (p) => {
        const r = rect(p);
        return r.top >= top - 1 && r.top + r.height <= bottom + 1;
      };
      return list.filter((p) => all || picked.includes(p.id) || within(p)).map((p) => p.id);
    }

    /** 给 notepics.compose 用：这几张各排在第几行前面、盖住哪几行 */
    function items(ids) {
      const { doc } = view.state;
      const line = (pos) => doc.lineAt(pos).number - 1;
      const middle = (b) => (b.top + b.bottom) / 2;
      return pics().list.filter((p) => !ids || ids.includes(p.id)).map((p) => {
        const { x, top, height } = rect(p);
        const a = view.lineBlockAtHeight(top);
        const z = view.lineBlockAtHeight(top + height);
        return {
          name: p.name,
          url: p.url,
          x,
          top,
          at: top <= middle(a) ? line(a.from) : line(a.to) + 1,
          until: top + height > middle(z) ? line(z.to) + 1 : line(z.from)
        };
      });
    }

    const plugin = ViewPlugin.fromClass(class {
      constructor(v) {
        view = v;
        layer = this;
        this.live = null; // 正在拖或拽着角的几张，松手才写回去
        this.room = 300;
        this.boxes = new Map();
        this.dom = document.createElement('div');
        this.dom.className = 'note-pics';
        this.dom.addEventListener('pointerdown', (e) => this.press(e));
        this.dom.addEventListener('mousedown', (e) => e.preventDefault()); // 光标留在正文里，键盘才接得上
        this.dom.addEventListener('contextmenu', (e) => this.menu(e));
        v.scrollDOM.appendChild(this.dom);
        this.measure();
      }

      update(u) {
        if (u.docChanged || u.geometryChanged || u.viewportChanged || u.selectionSet || u.focusChanged || u.transactions.length) this.measure();
      }

      destroy() {
        if (this.stop) this.stop();
        this.dom.remove();
      }

      measure() {
        view.requestMeasure({ key: this, read: () => this.read(), write: (at) => this.write(at) });
      }

      read() {
        const { list, picked } = pics();
        const page = view.contentDOM.getBoundingClientRect();
        const pane = view.scrollDOM.getBoundingClientRect();
        this.room = Math.max(60, page.width - PAD * 2);
        const left = page.left - pane.left + PAD;
        const top = view.documentTop - pane.top + view.scrollDOM.scrollTop;
        const rects = list.map((p) => rect(p));
        const caret = view.hasFocus && !picked.length && list.length ? view.coordsAtPos(view.state.selection.main.head) : null;
        const cx = caret && caret.left - page.left - PAD;
        const cy = caret && (caret.top + caret.bottom) / 2 - view.documentTop;
        const sel = chosen();
        return {
          left,
          top,
          bottom: Math.max(0, ...rects.map((r) => r.top + r.height)) + view.documentPadding.top + 24,
          list: list.map((p, i) => {
            const r = rects[i];
            const over = Boolean(caret) && cx >= r.x - 2 && cx <= r.x + r.width + 2 && cy >= r.top && cy <= r.top + r.height;
            return { p, r, over, on: sel.includes(p.id), one: picked.length === 1 && picked[0] === p.id };
          })
        };
      }

      write({ left, top, bottom, list }) {
        const host = view.dom.parentNode;
        host.style.setProperty('--pics-bottom', list.length ? `${Math.ceil(bottom)}px` : '0px');
        host.classList.toggle('has-pics', list.length > 0);
        host.classList.toggle('has-picked', pics().picked.length > 0);
        this.dom.style.transform = `translate(${left}px, ${top}px)`;
        const gone = new Set(this.boxes.keys());
        list.forEach(({ p, r, over, on, one }, i) => {
          gone.delete(p.id);
          const box = this.boxes.get(p.id) || this.build(p);
          Object.assign(box.style, { left: `${r.x}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px`, zIndex: i });
          box.classList.toggle('is-on', on);
          box.classList.toggle('is-one', one);
          box.classList.toggle('is-over', over); // 正往它底下写字，让一让
          box.classList.toggle('is-live', Boolean(this.live && this.live[p.id]));
        });
        for (const id of gone) {
          this.boxes.get(id).remove();
          this.boxes.delete(id);
        }
      }

      build(p) {
        const box = document.createElement('div');
        box.className = 'note-pic';
        box.dataset.id = p.id;
        const img = box.appendChild(new Image());
        img.draggable = false;
        img.alt = p.name;
        const lost = () => {
          box.classList.add('is-lost');
          box.dataset.name = `${p.name || '图'} 找不到了`;
        };
        img.addEventListener('error', lost);
        hooks.load(p).then((src) => { img.src = src; }, lost);
        for (const corner of ['nw', 'ne', 'sw', 'se']) {
          const grip = box.appendChild(document.createElement('i'));
          grip.className = `note-pic-grip is-${corner}`;
          grip.dataset.corner = corner;
        }
        this.boxes.set(p.id, box);
        this.dom.appendChild(box);
        return box;
      }

      find(e) {
        const box = e.target.closest('.note-pic');
        return box && pics().list.find((p) => p.id === box.dataset.id);
      }

      menu(e) {
        const p = this.find(e);
        if (!p) return;
        e.preventDefault();
        if (!chosen().includes(p.id)) pick([p.id]);
        view.focus();
        hooks.onMenu(p, { x: e.clientX, y: e.clientY });
      }

      press(e) {
        const p = this.find(e);
        const mac = /Mac/i.test(navigator.platform || '');
        if (!p || e.button || this.stop || (mac && e.ctrlKey)) return; // Mac 上 Ctrl 点一下是右键
        e.preventDefault();
        view.focus();
        const { corner } = e.target.dataset;
        const pane = view.scrollDOM;
        const box = this.boxes.get(p.id);
        const from = { x: e.clientX, y: e.clientY + pane.scrollTop };
        const start = {}; // 一起动的几张，各从哪儿出发
        let at = e;
        let timer = 0;
        try {
          box.setPointerCapture(e.pointerId);
        } catch (_e) { /* 指针已经抬起来了 */ }

        const begin = () => {
          const { picked } = pics();
          const group = !corner && picked.includes(p.id) ? picked : [p.id];
          if (group !== picked) pick(group);
          for (const q of pics().list) if (group.includes(q.id)) start[q.id] = rect(q);
          timer = setInterval(scroll, 16);
        };
        const draw = () => {
          const dx = at.clientX - from.x;
          const dy = at.clientY + pane.scrollTop - from.y;
          const highest = 4 - view.documentPadding.top;
          this.live = {};
          for (const [id, r] of Object.entries(start)) {
            this.live[id] = corner
              ? P.resize(r, corner, dx, dy, { left: -OUT, right: this.room + OUT, top: highest, width: this.room })
              : { x: Math.max(-OUT, Math.min(r.x + dx, this.room + OUT - r.width)), top: Math.max(highest, r.top + dy), width: r.width };
          }
          this.measure();
        };
        /** 拖到上下边上，页面跟着卷 */
        const scroll = () => {
          const { top, bottom } = pane.getBoundingClientRect();
          const step = at.clientY < top + 24 ? -7 : at.clientY > bottom - 24 ? 7 : 0;
          const was = pane.scrollTop;
          if (step) pane.scrollTop += step;
          if (pane.scrollTop !== was) draw();
        };
        const move = (ev) => {
          if (ev.pointerId !== e.pointerId) return;
          at = ev;
          if (!this.live && Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < 4) return;
          if (!this.live) begin();
          draw();
        };
        const up = (ev) => {
          if (ev.pointerId !== e.pointerId) return;
          const { live } = this;
          this.stop();
          if (live) {
            const list = pics().list.map((q) => (live[q.id] ? anchor(q, live[q.id]) : q));
            hooks.commit(list, Object.keys(live));
          } else if (e.shiftKey || e.ctrlKey || e.metaKey) {
            const { picked } = pics();
            pick(picked.includes(p.id) ? picked.filter((id) => id !== p.id) : [...picked, p.id]);
          } else {
            pick([p.id]);
            if (!corner) hooks.onView(p);
          }
        };
        const key = (ev) => {
          if (ev.key !== 'Escape' || !this.live) return;
          ev.preventDefault();
          ev.stopPropagation();
          this.stop();
        };
        const cancel = () => this.stop && this.stop();
        this.stop = () => {
          this.stop = null;
          this.live = null;
          clearInterval(timer);
          box.removeEventListener('pointermove', move);
          box.removeEventListener('pointerup', up);
          box.removeEventListener('pointercancel', cancel);
          window.removeEventListener('keydown', key, true);
          this.measure();
        };
        box.addEventListener('pointermove', move);
        box.addEventListener('pointerup', up);
        box.addEventListener('pointercancel', cancel);
        window.addEventListener('keydown', key, true);
      }
    });

    /** 选中的字被敲掉、剪掉、贴掉时，一起选中的图也走 */
    const together = EditorState.transactionExtender.of((tr) => {
      if (!view || !tr.docChanged || tr.startState !== view.state || tr.startState.selection.main.empty) return null;
      if (!tr.isUserEvent('input') && !tr.isUserEvent('delete')) return null;
      const ids = chosen();
      return ids.length ? { effects: dropPics.of(ids) } : null;
    });

    return {
      setup: (list) => [field.init(() => ({ list, picked: [] })), plugin, together],
      get list() {
        return pics().list;
      },
      get picked() {
        return pics().picked;
      },
      /** 一栏能摆多宽 */
      get room() {
        return layer.room;
      },
      chosen,
      items,
      anchor,
      /** 窗口里的一点，换成从正文左上角算起的坐标 */
      spot: ({ x, y }) => ({ x: x - view.contentDOM.getBoundingClientRect().left - PAD, top: y - view.documentTop })
    };
  }

  root.TodotNoteLayer = { create, field, follow, setPics, setPicked };
})(globalThis);
