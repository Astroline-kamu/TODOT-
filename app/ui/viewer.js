/**
 * 看大图：整个软件里点图片都进这里。
 * 滚轮、捏合按着指针放大缩小，没有上限；拖着走；小地图上拖框换地方；点空处、✕、Esc 关掉。
 * 镜头怎么算在 camera.js，窗口怎么开在 src/viewer.rs。
 */
(function () {
  'use strict';

  const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
  const $ = (id) => document.getElementById(id);
  const C = window.TodotCamera;

  const el = {
    stage: $('stage'),
    pic: $('pic'),
    cells: $('cells'),
    note: $('note'),
    name: $('picName'),
    size: $('picSize'),
    fit: $('btnFit'),
    open: $('btnOpen'),
    remove: $('btnRemove'),
    close: $('btnClose'),
    map: $('map'),
    mapPic: $('mapPic'),
    mapFrame: $('mapFrame')
  };

  const CELL = 12; // 一个像素占到这么多物理像素，就改成一格一格地画
  const MAP = { w: 208, h: 148 };

  let image = null; // 正在看的那张
  let pic = null; // { w, h }
  let cam = null;
  let map = null;
  let moved = false; // 自己动过镜头；没动过的话，窗口变大小就重新摆正
  let turn = 0; // 又开了一张，前一张还没读完的就作废
  let queued = 0;

  const stage = () => ({ w: window.innerWidth, h: window.innerHeight });
  const moving = () => /gif|webp|apng/.test(image.mime); // 可能会动的图，画布只能画出一帧

  // ---- 画 ----

  const patch = document.createElement('canvas');

  function drawCells(area) {
    const dpr = window.devicePixelRatio || 1;
    const { cells } = el;
    const [W, H] = [Math.round(area.w * dpr), Math.round(area.h * dpr)];
    if (cells.width !== W || cells.height !== H) Object.assign(cells, { width: W, height: H });
    const ctx = cells.getContext('2d');
    ctx.clearRect(0, 0, W, H);
    const { x0, x1, y0, y1 } = C.cells(cam, pic, area);
    const [n, m] = [x1 - x0, y1 - y0];
    if (n <= 0 || m <= 0) return;
    Object.assign(patch, { width: n, height: m });
    const small = patch.getContext('2d', { willReadFrequently: true });
    small.drawImage(el.pic, x0, y0, n, m, 0, 0, n, m);
    const px = cam.k * dpr;
    const X = (x) => (x - cam.x) * px + W / 2;
    const Y = (y) => (y - cam.y) * px + H / 2;
    if (px < 256) {
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(patch, X(x0), Y(y0), n * px, m * px);
      return;
    }
    // 一格比画布还大时，坐标太大画布会算不准，自己剪好了再填
    const { data } = small.getImageData(0, 0, n, m);
    const edge = (v, max) => Math.round(Math.min(Math.max(v, 0), max));
    for (let y = 0; y < m; y += 1) {
      for (let x = 0; x < n; x += 1) {
        const i = (y * n + x) * 4;
        const [l, r] = [edge(X(x0 + x), W), edge(X(x0 + x + 1), W)];
        const [t, b] = [edge(Y(y0 + y), H), edge(Y(y0 + y + 1), H)];
        ctx.fillStyle = `rgba(${data[i]}, ${data[i + 1]}, ${data[i + 2]}, ${data[i + 3] / 255})`;
        ctx.fillRect(l, t, r - l, b - t);
      }
    }
  }

  function draw() {
    queued = 0;
    if (!cam) return;
    const area = stage();
    const r = C.rect(cam, pic, area);
    const px = cam.k * (window.devicePixelRatio || 1);
    const byCell = moving() ? Math.max(r.w, r.h) > 4e5 : px >= CELL;
    el.pic.style.visibility = byCell ? 'hidden' : 'visible';
    el.cells.classList.toggle('hidden', !byCell);
    if (byCell) drawCells(area);
    else {
      el.pic.classList.toggle('is-blocky', px >= 3);
      Object.assign(el.pic.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.w}px`, height: `${r.h}px` });
    }
    el.fit.textContent = C.label(cam.k);
    el.map.classList.toggle('is-whole', C.whole(cam, pic, area));
    const f = C.frame(cam, pic, area, map);
    Object.assign(el.mapFrame.style, { left: `${f.left + 6}px`, top: `${f.top + 6}px`, width: `${f.w}px`, height: `${f.h}px` });
  }

  function redraw() {
    if (!queued) queued = requestAnimationFrame(draw);
  }

  function look(next) {
    cam = next;
    moved = true;
    redraw();
  }

  function reset() {
    cam = C.fit(pic, stage());
    moved = false;
    redraw();
  }

  function drawMap() {
    const s = Math.min(MAP.w / pic.w, MAP.h / pic.h);
    map = { w: Math.max(12, Math.round(pic.w * s)), h: Math.max(12, Math.round(pic.h * s)) };
    const dpr = window.devicePixelRatio || 1;
    Object.assign(el.mapPic, { width: map.w * dpr, height: map.h * dpr });
    Object.assign(el.mapPic.style, { width: `${map.w}px`, height: `${map.h}px` });
    const ctx = el.mapPic.getContext('2d');
    ctx.imageSmoothingEnabled = s < 2;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(el.pic, 0, 0, map.w * dpr, map.h * dpr);
  }

  // ---- 开和关 ----

  function say(text) {
    el.note.textContent = text;
    el.note.classList.toggle('hidden', !text);
  }

  async function open() {
    const mine = (turn += 1);
    const got = await invoke('get_viewer_image');
    if (mine !== turn || !got) return;
    forget();
    image = got.image;
    document.documentElement.dataset.theme = got.theme;
    el.name.textContent = image.name || '图片';
    el.name.title = image.name;
    el.size.textContent = '';
    el.fit.textContent = '';
    el.open.classList.toggle('hidden', !image.fileName);
    el.remove.classList.toggle('hidden', !image.removable);
    el.map.classList.add('hidden');
    say('');
    el.stage.classList.remove('is-away');
    try {
      const src = image.dataUrl || await invoke('read_image', { kind: image.kind, fileName: image.fileName, mime: image.mime });
      if (mine !== turn) return;
      el.pic.src = src;
      await el.pic.decode();
    } catch (_e) {
      if (mine === turn) say('这张图打不开，可能文件已经不在了');
      return;
    }
    if (mine !== turn) return;
    // 没写尺寸的 SVG 读出来是 0，给它一个
    pic = { w: el.pic.naturalWidth || 512, h: el.pic.naturalHeight || 512 };
    el.size.textContent = `${pic.w} × ${pic.h}`;
    el.map.classList.remove('hidden');
    drawMap();
    reset();
  }

  /** 收起来了：图放掉，别占着内存 */
  function forget() {
    image = null;
    pic = null;
    cam = null;
    el.pic.removeAttribute('src');
    el.pic.style.visibility = 'hidden';
    el.cells.width = 0;
    el.cells.classList.add('hidden');
  }

  function close(remove = false) {
    if (!image) return;
    turn += 1;
    el.stage.classList.add('is-away');
    invoke('close_image_viewer', { remove });
  }

  window.__todotViewerOpen = open;
  window.__todotViewerDormant = () => {
    turn += 1;
    el.stage.classList.add('is-away');
    forget();
  };

  // ---- 手 ----

  const at = (e) => ({ x: e.clientX, y: e.clientY });
  function onPic(p) {
    if (!cam) return false;
    const r = C.rect(cam, pic, stage());
    return p.x >= r.left && p.x <= r.left + r.w && p.y >= r.top && p.y <= r.top + r.h;
  }
  const zoomAt = (factor, p) => cam && look(C.zoom(cam, factor, p, pic, stage()));
  const middle = () => ({ x: window.innerWidth / 2, y: window.innerHeight / 2 });

  let held = null; // 按着的时候：{ x, y 上一处, far 挪开过 }
  el.stage.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    held = { ...at(e), from: at(e), far: false };
    el.stage.setPointerCapture(e.pointerId);
  });
  el.stage.addEventListener('pointermove', (e) => {
    const p = at(e);
    if (!held) {
      el.stage.classList.toggle('on-pic', onPic(p));
      return;
    }
    if (!held.far && Math.hypot(p.x - held.from.x, p.y - held.from.y) < 4) return;
    held.far = true;
    el.stage.classList.add('is-held');
    if (cam) look(C.pan(cam, p.x - held.x, p.y - held.y, pic, stage()));
    Object.assign(held, p);
  });
  const letGo = (e) => {
    if (!held) return;
    const click = e.type === 'pointerup' && !held.far;
    held = null;
    el.stage.classList.remove('is-held');
    if (click && !onPic(at(e))) close();
  };
  el.stage.addEventListener('pointerup', letGo);
  el.stage.addEventListener('pointercancel', letGo);
  el.stage.addEventListener('dblclick', (e) => {
    if (!cam || !onPic(at(e))) return;
    if (moved) reset();
    else zoomAt(Math.max(1 / cam.k, 2.5), at(e));
  });

  window.addEventListener('wheel', (e) => {
    e.preventDefault();
    if (pinch) return;
    const step = (e.deltaY || e.deltaX) * (e.deltaMode ? 16 : 1);
    zoomAt(Math.exp(-Math.min(Math.max(step, -240), 240) * (e.ctrlKey ? 0.01 : 0.0022)), at(e));
  }, { passive: false });

  // Mac 触控板捏合走的是这一套
  let pinch = 0;
  window.addEventListener('gesturestart', (e) => {
    e.preventDefault();
    pinch = 1;
  });
  window.addEventListener('gesturechange', (e) => {
    e.preventDefault();
    zoomAt(e.scale / pinch, at(e));
    pinch = e.scale;
  });
  window.addEventListener('gestureend', (e) => {
    e.preventDefault();
    pinch = 0;
  });

  const jump = (e) => {
    if (!cam) return;
    const box = el.mapPic.getBoundingClientRect();
    const to = (v, size, full) => Math.min(Math.max(v / size, 0), 1) * full;
    look({ ...cam, x: to(e.clientX - box.left, box.width, pic.w), y: to(e.clientY - box.top, box.height, pic.h) });
  };
  el.map.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    el.map.setPointerCapture(e.pointerId);
    jump(e);
  });
  el.map.addEventListener('pointermove', (e) => {
    if (el.map.hasPointerCapture(e.pointerId)) jump(e);
  });

  el.fit.addEventListener('click', () => cam && reset());
  el.close.addEventListener('click', () => close());
  el.remove.addEventListener('click', () => close(true));
  el.open.addEventListener('click', async () => {
    try {
      await invoke('open_attachment', { kind: image.kind, fileName: image.fileName });
      close(); // 不收起来的话，打开的软件压在底下看不见
    } catch (_e) {
      say('这张图打不开，可能文件已经不在了');
    }
  });

  window.addEventListener('keydown', (e) => {
    if (!image) return;
    const step = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
    if (e.key === 'Escape') close();
    else if ((e.key === 'Delete' || e.key === 'Backspace') && image.removable) close(true);
    else if (e.key === '0' && cam) reset();
    else if (e.key === '1' && cam) zoomAt(1 / cam.k, middle());
    else if (e.key === '+' || e.key === '=') zoomAt(1.25, middle());
    else if (e.key === '-') zoomAt(0.8, middle());
    else if (step && cam) look(C.pan(cam, step[0] * 80, step[1] * 80, pic, stage()));
    else return;
    e.preventDefault();
  });
  window.addEventListener('contextmenu', (e) => e.preventDefault());
  window.addEventListener('resize', () => {
    if (!cam) return;
    if (moved) look(C.keep(cam, pic, stage()));
    else reset();
  });

  open();
})();
