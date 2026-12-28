/**
 * 看图窗口的镜头：只算数，不碰页面。
 * 镜头 = { x, y, k }：画面正中对着图上哪一点（图自己的像素），一个像素放多大。
 * 位置记的是图上的点而不是屏幕上的偏移，所以放到几万亿倍也不会糊掉小数。
 */
(function (root) {
  'use strict';

  const MAX = 1e13; // 再往上双精度的小数就不够用了，那时一个像素早就比太阳系还大
  const clamp = (v, lo, hi) => Math.min(Math.max(v, lo), hi);

  /** 整张放进画面里：四周留 pad，本来就小的不硬撑大 */
  function fit(pic, stage, pad = 64) {
    const k = Math.min((stage.w - pad * 2) / pic.w, (stage.h - pad * 2) / pic.h, 1);
    return { x: pic.w / 2, y: pic.h / 2, k: Math.max(k, 1e-6) };
  }

  /** 图此刻在画面上占的地方 */
  function rect(cam, pic, stage) {
    return {
      left: stage.w / 2 - cam.x * cam.k,
      top: stage.h / 2 - cam.y * cam.k,
      w: pic.w * cam.k,
      h: pic.h * cam.k
    };
  }

  /** 图拖出去也得留一角在画面里，不然找不回来 */
  function keep(cam, pic, stage, edge = 48) {
    const slack = (side, size) => Math.max(0, side / 2 - Math.min(edge, size * cam.k)) / cam.k;
    const sx = slack(stage.w, pic.w);
    const sy = slack(stage.h, pic.h);
    return { ...cam, x: clamp(cam.x, -sx, pic.w + sx), y: clamp(cam.y, -sy, pic.h + sy) };
  }

  /** 按着画面上的 at 这一点放大或缩小，那一点底下的东西不动 */
  function zoom(cam, factor, at, pic, stage) {
    const min = Math.min(1, 24 / Math.max(pic.w, pic.h)); // 缩到只剩一粒就停
    const k = clamp(cam.k * factor, min, MAX);
    const dx = at.x - stage.w / 2;
    const dy = at.y - stage.h / 2;
    return keep({ x: cam.x + dx / cam.k - dx / k, y: cam.y + dy / cam.k - dy / k, k }, pic, stage);
  }

  const pan = (cam, dx, dy, pic, stage) => keep({ ...cam, x: cam.x - dx / cam.k, y: cam.y - dy / cam.k }, pic, stage);

  /** 画面里看得见的那几格像素，[from, to) */
  function cells(cam, pic, stage) {
    const span = (c, half, size) => [clamp(Math.floor(c - half), 0, size), clamp(Math.ceil(c + half), 0, size)];
    const [x0, x1] = span(cam.x, stage.w / 2 / cam.k, pic.w);
    const [y0, y1] = span(cam.y, stage.h / 2 / cam.k, pic.h);
    return { x0, x1, y0, y1 };
  }

  /** 小地图上的框：看得见的那一块，太小了也留个看得清的记号 */
  function frame(cam, pic, stage, map, least = 9) {
    const side = (c, half, size, full) => {
      const a = clamp((c - half) / size, 0, 1) * full;
      const b = clamp((c + half) / size, 0, 1) * full;
      if (b - a >= least) return [a, b - a];
      return [clamp((a + b) / 2 - least / 2, 0, Math.max(0, full - least)), Math.min(least, full)];
    };
    const [left, w] = side(cam.x, stage.w / 2 / cam.k, pic.w, map.w);
    const [top, h] = side(cam.y, stage.h / 2 / cam.k, pic.h, map.h);
    return { left, top, w, h };
  }

  /** 是不是整张都在画面里 */
  function whole(cam, pic, stage) {
    const r = rect(cam, pic, stage);
    return r.left >= -0.5 && r.top >= -0.5 && r.left + r.w <= stage.w + 0.5 && r.top + r.h <= stage.h + 0.5;
  }

  function label(k) {
    if (k < 0.1) return `${(k * 100).toFixed(1)}%`;
    if (k < 100) return `${Math.round(k * 100)}%`;
    const [unit, name] = k >= 1e12 ? [1e12, ' 万亿'] : k >= 1e8 ? [1e8, ' 亿'] : k >= 1e4 ? [1e4, ' 万'] : [1, ' '];
    const n = k / unit;
    return `${n >= 100 ? Math.round(n) : Number(n.toPrecision(3))}${name}倍`;
  }

  const api = { fit, rect, keep, zoom, pan, cells, frame, whole, label, MAX };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotCamera = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
