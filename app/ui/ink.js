/**
 * 水墨外观的画与动。
 * 只对比列表重画前后的差别来配动画，不碰数据和业务逻辑。一直在动的雾、船、雁在 ink-live.js。
 */
(() => {
  'use strict';
  const widget = document.getElementById('todoWidget');
  const $ = (id) => document.getElementById(id);
  const root = document.documentElement;
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  const scene = $('inkScene');
  const lists = [$('carryoverList'), $('activeList'), $('doneList')];
  const DUR = 1700;
  const CROWD = 3; // 一次变动超过这么多条（换数据目录、批量恢复）就不逐条放动画
  const playing = new Map(); // id → { cls, at }
  let before = null; // id → { li, ul, done, important, rect }

  const place = (rect) => {
    const w = widget.getBoundingClientRect();
    return { left: rect.left - w.left, top: rect.top - w.top, width: rect.width, height: rect.height };
  };
  const spawn = (cls, css, ms) => {
    const n = document.createElement('span');
    n.className = cls;
    n.style.cssText = css;
    widget.append(n);
    setTimeout(() => n.remove(), ms);
    return n;
  };

  function snapshot() {
    const now = new Map();
    for (const ul of lists) {
      if (ul.closest('.hidden')) continue;
      for (const li of ul.children) {
        const id = li.dataset.id;
        const done = li.classList.contains('is-done');
        now.set(id, { li, ul, done, important: li.classList.contains('is-important'), rect: place(li.getBoundingClientRect()) });
      }
    }
    return now;
  }

  function setLoad(open) {
    scene.style.setProperty('--load', Math.min(1, open / 5).toFixed(2));
    widget.classList.toggle('is-clear', open === 0);
  }

  function onLists() {
    if ($('listView').classList.contains('hidden') || !$('searchResultsSection').classList.contains('hidden')) return;
    const now = snapshot();
    const t = performance.now();

    if (before && !calm.matches) {
      const added = [...now].filter(([id, v]) => !before.has(id) && !v.done).length;
      // “已完成”收起时，刚勾掉的那条只是藏起来了，不算删除
      const kept = new Set(lists.flatMap((ul) => [...ul.children].map((li) => li.dataset.id)));
      const gone = [...before].filter(([id, old]) => !kept.has(id) && !old.ul.closest('.hidden'));
      for (const [id, v] of now) {
        const old = before.get(id);
        if (!old && !v.done && added <= CROWD) {
          playing.set(id, { cls: 'ink-new', at: t });
          const [x, y] = [v.rect.left + 34, v.rect.top + 22];
          const from = $('addForm').getBoundingClientRect().bottom - widget.getBoundingClientRect().top - y;
          spawn('ink-drop', `left:${x}px;top:${y}px;--from:${Math.min(-14, from)}px`, 400);
          spawn('ink-blot', `left:${x}px;top:${y}px`, 1300);
        } else if (old && !old.done && v.done) {
          playing.set(id, { cls: 'ink-struck', at: t });
          v.li.style.setProperty('--was', old.li.querySelector('.card-time-fill')?.style.getPropertyValue('--to') || '0%');
        } else if (old && !old.important && v.important) {
          playing.set(id, { cls: 'ink-stamped', at: t });
        }
      }
      for (const [, old] of gone.length <= CROWD ? gone : []) {
        const g = old.li.cloneNode(true);
        g.classList.remove('ink-new', 'ink-struck', 'ink-stamped');
        g.classList.add('ink-ghost');
        g.style.cssText = `left:${old.rect.left}px;top:${old.rect.top}px;width:${old.rect.width}px;height:${old.rect.height}px`;
        g.removeAttribute('data-id');
        widget.append(g);
        setTimeout(() => g.remove(), 700);
      }
    }
    // 界面可能在动画中途又重画一次，按已经过去的时间接着放
    for (const [id, p] of playing) {
      const v = now.get(id);
      if (!v || t - p.at > DUR) { playing.delete(id); continue; }
      v.li.style.setProperty('--late', `${-(t - p.at)}ms`);
      v.li.classList.add(p.cls);
    }
    before = now;
    let open = 0;
    for (const v of now.values()) if (!v.done) open += 1;
    setLoad(open);
  }

  let queued = false;
  const mo = new MutationObserver(() => {
    if (queued) return;
    queued = true;
    queueMicrotask(() => { queued = false; onLists(); mo.takeRecords(); });
  });
  lists.forEach((ul) => mo.observe(ul, { childList: true }));
  setLoad(5);

  // 翻页：雾起雾散
  const pages = ['detailView', 'notesView', 'historyView', 'settingsView'].map($);
  let paged = false;
  new MutationObserver(() => {
    const page = pages.find((p) => !p.classList.contains('hidden'));
    if (Boolean(page) === paged) return;
    paged = Boolean(page);
    if (calm.matches || widget.classList.contains('is-shaded')) return;
    if (page) {
      page.classList.add('ink-fog-in');
      setTimeout(() => page.classList.remove('ink-fog-in'), 720);
    } else {
      spawn('ink-fog-out', '', 660);
    }
  }).observe(widget, { subtree: true, attributes: true, attributeFilter: ['class'] });

  // 换天：先截下这次点击，等墨滴落到纸上再真正切主题，新画面顺着墨边露出来
  let flowing = false;
  let letThrough = false;
  let flow = null;
  let hurried = false;
  let muteUntil = 0;
  let settled = Promise.resolve();
  // 洇到一半就急着点别的：立刻洇完，把这一下补给底下真正的按钮
  window.addEventListener('pointerdown', (e) => {
    hurried = Boolean(flow) && e.button === 0;
    flow?.skipTransition();
  }, true);
  // 过场里按下的那一下，WebKit 不会给按钮派发 click，抬手时自己补一个
  window.addEventListener('pointerup', (e) => {
    if (!hurried) return;
    hurried = false;
    muteUntil = performance.now() + 60;
    const [x, y] = [e.clientX, e.clientY];
    settled.then(() => {
      const el = document.elementFromPoint(x, y);
      if (!el || el === root) return;
      el.closest('input, textarea')?.focus();
      el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: x, clientY: y }));
    });
  }, true);
  window.addEventListener('click', (e) => {
    if (e.isTrusted && performance.now() < muteUntil) {
      e.preventDefault();
      e.stopImmediatePropagation();
      return;
    }
    const btn = e.target.closest?.('#btnTheme, [data-set-theme]');
    if (!btn || letThrough || calm.matches || !document.startViewTransition) return;
    const now = root.dataset.theme;
    const next = btn.dataset.setTheme || (now === 'ceramic' ? 'graphite' : 'ceramic');
    if (next === now) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!flowing) pour(btn, next);
  }, true);

  const rand = (a, b) => a + Math.random() * (b - a);
  // 每种墨形里，从中心起多大一块是实心的（占半径的比例），用来算什么时候真正铺满
  const SOLID = { spread: 0.50, burst: 0.44, splat: 0.46, wet: 0.56, water: 0.56, 'water-splat': 0.46 };
  const INKS = ['spread', 'burst', 'splat', 'wet'];
  const WATERS = ['water', 'water-splat', 'wet'];
  // 先把墨形解码好留着，头一回切换才不会空一拍
  const warm = Object.keys(SOLID).map((n) => {
    const img = new Image();
    img.src = `ink/ink-${n}.png`;
    img.decode?.().catch(() => {});
    return img;
  });

  // 这次怎么落：多半是散落 2–5 滴，偶尔是手腕一甩、连成一串
  // at 是落纸的时刻（占全程的比例），size 是墨量，bend 越小头一下铺得越猛
  function compose(w, h, looks) {
    const way = Math.random() < 0.72 || compose.last === 'string' ? 'scatter' : 'string';
    compose.last = way;
    const out = [];
    // 墨形轮着用，同一回里尽量不重样
    const deck = [...looks].sort(() => Math.random() - 0.5);
    const add = (x, y, size, at) => out.push({ x: x * w, y: y * h, look: deck[out.length % deck.length], size, at, end: rand(0.8, 1), bend: rand(0.38, 0.6) });
    if (way === 'scatter') {
      const n = 2 + Math.floor(Math.random() * 4);
      for (let i = 0; i < n; i += 1) {
        // 多试几个位置，留离别的墨最远的那个：随机，但不挤
        let best = null;
        for (let k = 0; k < 7; k += 1) {
          const c = { x: rand(0.06, 0.94), y: rand(0.06, 0.94) };
          c.gap = out.length ? Math.min(...out.map((d) => Math.hypot(d.x - c.x * w, d.y - c.y * h))) : 0;
          if (!best || c.gap > best.gap) best = c;
        }
        add(best.x, best.y, rand(0.1, 1), i ? rand(0.03, 0.3) : 0);
      }
    } else {
      const n = 3 + Math.floor(Math.random() * 3);
      const flip = Math.random() < 0.5;
      const [y0, y1] = Math.random() < 0.5 ? [rand(0.1, 0.3), rand(0.65, 0.9)] : [rand(0.7, 0.9), rand(0.1, 0.35)];
      for (let i = 0; i < n; i += 1) {
        const t = i / (n - 1);
        add(0.1 + 0.8 * (flip ? 1 - t : t) + rand(-0.04, 0.04), y0 + (y1 - y0) * t + Math.sin(t * Math.PI) * 0.08, Math.max(0.1, 0.95 - t * 0.75 + rand(-0.1, 0.1)), t * 0.26);
      }
    }
    return out;
  }

  // 把所有落点算成一段关键帧；一铺满就收尾，不多等
  function choreograph(drops, w, h) {
    const far = (d) => Math.hypot(Math.max(d.x, w - d.x), Math.max(d.y, h - d.y));
    const most = drops.reduce((a, d) => (d.size > a.size ? d : a));
    drops.forEach((d) => {
      // 墨最多的那滴兜底铺满，其余大小不一，互相吃进去
      d.reach = far(d) * (d === most ? 1.04 : 0.22 + 0.5 * d.size);
      if (d === most) d.end = 1;
    });
    // 后落的要赶在那块纸被淹之前落下，不然就白落了
    [...drops].sort((a, b) => a.at - b.at).forEach((d, i, all) => {
      const flooded = Math.min(1, ...all.slice(0, i).map((o) => o.at + (o.end - o.at) * (Math.hypot(d.x - o.x, d.y - o.y) / o.reach) ** (1 / o.bend)));
      d.at = Math.min(d.at, flooded * 0.5);
    });
    // 一沾纸就猛地铺开，越往外越慢
    const radius = (d, t) => (t <= d.at ? 0 : d.reach * Math.min(1, (t - d.at) / (d.end - d.at)) ** d.bend);
    const covered = (radii) => {
      for (let i = 0; i <= 8; i += 1) for (let j = 0; j <= 14; j += 1) {
        if (!drops.some((d, k) => Math.hypot(d.x - w * i / 8, d.y - h * j / 14) <= radii[k])) return false;
      }
      return true;
    };
    const STEPS = 110;
    const frames = [];
    for (let i = 0; i <= STEPS; i += 1) {
      const radii = drops.map((d) => radius(d, i / STEPS));
      frames.push(radii);
      if (covered(radii)) break;
    }
    const last = frames.length - 1;
    const css = frames.map((radii, i) => {
      const full = radii.map((v, k) => v * 2 / SOLID[drops[k].look]);
      const size = full.map((v) => `${v.toFixed(1)}px ${v.toFixed(1)}px`).join(', ');
      const pos = full.map((v, k) => `${(drops[k].x - v / 2).toFixed(1)}px ${(drops[k].y - v / 2).toFixed(1)}px`).join(', ');
      return `${(i / last * 100).toFixed(2)}% { -webkit-mask-size: ${size}; mask-size: ${size}; -webkit-mask-position: ${pos}; mask-position: ${pos}; }`;
    }).join('\n');
    return { share: last / STEPS, images: drops.map((d) => `url("ink/ink-${d.look}.png")`).join(', '), css };
  }

  const flowCss = document.head.appendChild(document.createElement('style'));

  function pour(btn, next) {
    flowing = true;
    const water = next === 'ceramic';
    const [w, h] = [window.innerWidth, window.innerHeight];
    const { share, images, css } = choreograph(compose(w, h, water ? WATERS : INKS), w, h);
    const total = Math.max(1500, rand(2300, 2900) * share);
    flowCss.textContent = `@keyframes inkFlow { ${css} }
      html[data-ink-switch]::view-transition-new(root) { -webkit-mask-image: ${images}; mask-image: ${images}; animation: inkFlow ${total.toFixed(0)}ms linear both; }`;

    // 纸先变实，挡住底下系统玻璃换深浅的那一跳；洇完再透回去
    root.classList.add('ink-solid');
    setTimeout(() => {
      root.dataset.inkSwitch = water ? 'water' : 'ink';
      const done = () => {
        delete root.dataset.inkSwitch;
        root.classList.remove('ink-solid');
        flowing = false;
        flow = null;
      };
      try {
        flow = document.startViewTransition(() => new Promise((ok) => {
          const seen = new MutationObserver(() => { if (root.dataset.theme === next) finish(); });
          const late = setTimeout(finish, 600);
          function finish() { seen.disconnect(); clearTimeout(late); ok(); }
          seen.observe(root, { attributes: true, attributeFilter: ['data-theme'] });
          letThrough = true;
          btn.click();
          letThrough = false;
        }));
        flow.ready.catch(() => {});
        settled = flow.finished.then(done, done);
      } catch (_e) {
        done();
        letThrough = true;
        btn.click();
        letThrough = false;
      }
    }, 130);
  }

  // 滚动：远近错开
  const box = $('listScroll');
  let raf = 0;
  box.addEventListener('scroll', () => {
    if (raf || calm.matches) return;
    raf = requestAnimationFrame(() => { raf = 0; scene.style.setProperty('--sy', Math.min(90, box.scrollTop * 0.5).toFixed(1)); });
  }, { passive: true });
  scene.style.setProperty('--sy', '0');
})();
