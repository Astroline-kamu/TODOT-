/**
 * 画里一直在动的部分：每条任务线上划船的人、缓缓漂着的山、水上的细波、山间的雾、偶尔过的一行雁。
 * 一格一格画，跟老水墨动画片一样：鼠标在窗口上或正用着时一秒 8 格，晾在一边时减半，山水和雾再减半。
 * 看不见的不画；窗口收起、挡住、进了别的页或换天时全停。
 */
(() => {
  'use strict';
  const FPS = { near: 8, away: 4 };
  const $ = (id) => document.getElementById(id);
  const root = document.documentElement;
  const widget = $('todoWidget');
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  const boat = $('inkBoat');
  const mists = [
    { el: $('mistHigh'), speed: 5, x: 260 },
    { el: $('mistLow'), speed: 9, x: 0 }
  ];
  const MIST_TILE = 720; // 与 ink.css 里雾的图宽一致

  // 山像坐在船上看：几层往同一边漂，越近漂得越多（宽 480 时最多这么多像素）
  const hills = [['ink-far', 5], ['ink-mid', 11], ['ink-near', 19], ['ink-shore', 28]]
    .map(([name, reach]) => ({ el: widget.querySelector(`.${name}`), reach }));
  const waves = [...$('inkWater').children].map((el, i) => ({ el, speed: i ? 7 : -4, x: i ? 210 : 0, lift: i * 2 }));
  const WAVE_TILE = 480; // 与 ink.css 里水纹的图宽一致
  let drift = 0;

  const ease = (u) => u * u * (3 - 2 * u);
  const half = (v) => Math.round(v * 2) / 2; // 对齐到半个像素，小图不发虚

  // ---- 船夫：入水、往后推、提桨、送回，船跟着一窜一缓；各划各的，时不时歇一口气
  const crew = new Map(); // 任务 id → { stroke, rest }，列表重画后接着原来的动作划
  let ferries = [];
  const inView = new Set();
  const watch = new IntersectionObserver((seen) => {
    for (const e of seen) inView[e.isIntersecting ? 'add' : 'delete'](e.target);
  }, { root: $('listScroll') });

  function muster() {
    watch.disconnect();
    inView.clear();
    ferries = [...widget.querySelectorAll('#carryoverList .ferry, #activeList .ferry')].filter((svg) => !svg.classList.contains('is-moored')).map((svg) => {
      const id = svg.closest('.todo-item').dataset.id;
      if (!crew.has(id)) crew.set(id, { stroke: Math.random(), rest: 0 });
      watch.observe(svg);
      const f = { svg, who: crew.get(id), man: svg.querySelector('.ferry-man'), oar: svg.querySelector('.ferry-oar'), ripple: svg.querySelector('.ferry-ripple') };
      pose(f);
      return f;
    });
    const ids = new Set(ferries.map((f) => f.svg.closest('.todo-item').dataset.id));
    for (const id of crew.keys()) if (!ids.has(id)) crew.delete(id);
  }

  function pose({ svg, who, man, oar, ripple }) {
    const wet = who.stroke < 0.42;
    const pull = wet ? ease(who.stroke / 0.42) : 1 - ease((who.stroke - 0.42) / 0.58);
    man.setAttribute('transform', `rotate(${(-6 + pull * 17).toFixed(1)} 8.8 14.3)`);
    oar.setAttribute('transform', `translate(${(-0.9 + pull * 2.4).toFixed(2)} ${wet ? 0 : -1.2}) rotate(${(-22 + pull * 40).toFixed(1)} 9.8 8.4)`);
    ripple.setAttribute('transform', `translate(${(-pull * 5).toFixed(2)} 0)`);
    ripple.style.opacity = wet ? 0.65 : (0.65 * pull).toFixed(2);
    svg.style.transform = `translate(${half(pull * 2 - 1)}px, 0) rotate(${(pull * 2 - 1).toFixed(1)}deg)`;
  }

  function row(dt) {
    for (const f of ferries) {
      if (!inView.has(f.svg)) continue;
      const w = f.who;
      if (w.rest > 0) {
        w.rest -= dt;
        continue;
      }
      w.stroke += dt / 2.8;
      if (w.stroke >= 1) {
        w.stroke = 0;
        if (Math.random() < 0.3) w.rest = 1.5 + Math.random() * 3;
      }
      pose(f);
    }
  }

  // ---- 雁：排成人字，隔几分钟从山前过一回
  const SVG = 'http://www.w3.org/2000/svg';
  const FLOCK = [[0, 12], [13, 7], [15, 18], [27, 2], [30, 25], [43, 30], [58, 33]];
  let geese = null;
  let geeseUp = false; // 雁飞得快，过境时按满格画
  let nextGeese = 12;

  function releaseGeese() {
    const svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('class', 'ink-geese');
    svg.setAttribute('aria-hidden', 'true');
    const toLeft = Math.random() < 0.5;
    const wings = FLOCK.map(([x, y]) => {
      const p = document.createElementNS(SVG, 'path');
      p.setAttribute('fill', 'none');
      p.setAttribute('stroke', 'currentColor');
      p.setAttribute('stroke-width', '1.1');
      p.setAttribute('stroke-linecap', 'round');
      svg.append(p);
      return { p, x: toLeft ? x : 70 - x, y: y * 0.8, beat: Math.random() };
    });
    $('inkScene').after(svg);
    geeseUp = true;
    const [w, h] = [widget.clientWidth, widget.clientHeight];
    geese = { svg, wings, w, x: toLeft ? w + 10 : -90, dir: toLeft ? -1 : 1, y: h * (0.42 + Math.random() * 0.12) };
  }

  function flyGeese(dt) {
    if (!geese) {
      nextGeese -= dt;
      if (nextGeese <= 0) {
        releaseGeese();
        sync();
      }
      return;
    }
    const g = geese;
    g.x += g.dir * 24 * dt;
    g.y -= 1.2 * dt;
    g.svg.style.transform = `translate(${half(g.x)}px, ${half(g.y)}px)`;
    for (const b of g.wings) {
      b.beat = (b.beat + dt / 0.9) % 1;
      const up = (Math.sin(b.beat * Math.PI * 2) * 2.4).toFixed(1);
      b.p.setAttribute('d', `M${b.x} ${b.y - up}q2.6 -.6 4 ${1 + +up}q1.4 ${-1 - up} 4 ${-1 - up}`);
    }
    if (g.x < -95 || g.x > g.w + 15) {
      g.svg.remove();
      geese = null;
      geeseUp = false;
      sync();
      nextGeese = 100 + Math.random() * 140;
    }
  }

  let sway = 0;
  let beat = 0;
  function tick() {
    const dt = 1 / pace;
    row(dt);
    flyGeese(dt);
    if (widget.classList.contains('is-clear')) {
      sway += dt;
      boat.style.rotate = `${(Math.sin(sway * 1.4) * 1.6).toFixed(2)}deg`;
    }
    beat ^= 1;
    if (beat) return; // 山、水、雾都走得慢，隔一格画一次就够
    const slow = (pace / FPS.near) * dt * 2; // 晾着时走慢些，步子不变大
    for (const m of mists) {
      m.x = (m.x + m.speed * slow) % MIST_TILE;
      m.el.style.transform = `translate3d(${-half(m.x)}px, 0, 0)`;
    }
    drift += slow;
    const side = 0.7 * Math.sin(drift / 11) + 0.3 * Math.sin(drift / 6.3); // 两个节拍叠着，看不出来回
    const scale = Math.max(480, widget.clientWidth) / 480;
    for (const h of hills) h.el.style.setProperty('--dx', `${half(side * h.reach * scale)}px`);
    for (const w of waves) {
      w.x = (w.x + w.speed * slow + WAVE_TILE) % WAVE_TILE;
      w.el.style.transform = `translate3d(${-half(w.x)}px, ${(Math.sin(drift * 0.9 + w.lift) * 0.8).toFixed(1)}px, 0)`;
    }
  }

  // ---- 开停与快慢：只在清单这一页、看得见的时候画
  let timer = 0;
  let pace = 0;
  let hovering = false;
  const attended = () => hovering || document.hasFocus();

  function sync() {
    const cls = widget.classList;
    const rest = document.hidden || calm.matches || root.dataset.inkSwitch || cls.contains('is-shaded') || cls.contains('is-dock-retracted') || $('listView').classList.contains('hidden');
    const want = rest ? 0 : attended() || geeseUp ? FPS.near : FPS.away;
    if (want === pace) return;
    clearInterval(timer);
    pace = want;
    if (pace) timer = setInterval(tick, 1000 / pace);
  }
  root.addEventListener('pointerenter', () => { hovering = true; sync(); });
  root.addEventListener('pointerleave', () => { hovering = false; sync(); });
  window.addEventListener('focus', sync);
  window.addEventListener('blur', sync);
  document.addEventListener('visibilitychange', sync);
  calm.addEventListener('change', sync);
  new MutationObserver(sync).observe(root, { attributes: true, attributeFilter: ['data-ink-switch'] });
  const looks = new MutationObserver(sync);
  looks.observe(widget, { attributes: true, attributeFilter: ['class'] });
  looks.observe($('listView'), { attributes: true, attributeFilter: ['class'] });
  const lists = new MutationObserver(muster);
  for (const id of ['carryoverList', 'activeList']) lists.observe($(id), { childList: true });
  muster();
  sync();
})();
