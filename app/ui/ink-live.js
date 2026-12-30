/**
 * 画里一直在动的部分：每条任务线上划船的人、一直往左退的山、水上的细波、山间的雾、偶尔过的一行雁。
 * 一格一格画，跟老水墨动画片一样：鼠标在窗口上或正用着时一秒 12 格，晾在一边时 4 格。
 * 格数会变，速度不变：山水什么时候看都是同一个慢步子。
 * 看不见的不画；窗口收起、挡住、进了别的页或换天时全停。
 */
(() => {
  'use strict';
  const FPS = { near: 12, away: 4 };
  const $ = (id) => document.getElementById(id);
  const root = document.documentElement;
  const widget = $('todoWidget');
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  const scene = $('inkScene');
  const water = $('inkWater');
  const boat = $('inkBoat');
  const mists = [
    { el: $('mistHigh'), speed: 1.6, x: 260 },
    { el: $('mistLow'), speed: 2.6, x: 0 }
  ];
  const MIST_TILE = 720; // 与 ink.css 里雾的图宽一致

  // 坐船往右走，山一直往左退：越近越快（宽 480 时每秒这么多像素）；tile 与 ink.css 里的 --w 一致
  // 近处两层边缘利落，停在半个像素上会一虚一实地闪，所以只走整像素；速度能整除每秒的格数，步子才匀
  const hills = [['ink-far', 1200, 0.4], ['ink-mid', 1080, 1], ['ink-near', 960, 2, true], ['ink-shore', 1020, 4, true]]
    .map(([name, tile, speed, crisp]) => ({ el: widget.querySelector(`.${name}`), tile, speed, crisp, x: 0 }));
  const waves = [...water.children].map((el, i) => ({ el, speed: i ? 6 : 3.5, x: i ? 210 : 0, lift: i * 2 }));
  const WAVE_TILE = 480; // 与 ink.css 里水纹的图宽一致
  let drift = 0;

  const ease = (u) => u * u * (3 - 2 * u);
  const half = (v) => Math.round(v * 2) / 2; // 对齐到半个像素，小图不发虚
  const whole = (v) => Math.floor(v * devicePixelRatio + 0.01) / devicePixelRatio; // 对齐到屏幕的整像素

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
    scene.after(svg);
    geeseUp = true;
    const [w, h] = [window.innerWidth, widget.clientHeight];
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

  // ---- 窗口的宽窄：山照着窗口宽度放大缩小，最窄按 480 算
  let wide = 0;  // 山眼下是照多宽画的
  let span = 0;  // 该有多宽
  let stage = 0; // 雾和水铺了多宽
  let settling = 0;

  /**
   * 山摆在哪儿。大小和位置必须在同一帧里一起改：
   * 大小当场变、位置等下一格才跟上的话，拖一下山就往旁边蹦一下，再蹦回来。
   */
  function lay() {
    const scale = span / 480;
    for (const h of hills) {
      const at = h.x * scale;
      h.el.style.setProperty('--dx', `${-(h.crisp ? whole(at) : at).toFixed(2)}px`);
    }
  }

  /**
   * 窗口在变宽变窄。照新宽度重画四幅长卷太慢，拖一步画一遍，手已经走远了；
   * 所以先把画好的整张拉伸，停了手再重画清楚。拉伸和重画落在同样的地方，换的时候看不出来。
   */
  function fit() {
    const w = window.innerWidth;
    if (geese) geese.w = w; // 过境的雁飞到新的边上才算走
    if (w > stage) spread(w);
    if (Math.max(480, w) === span) return;
    span = Math.max(480, w);
    clearTimeout(settling);
    const k = span / wide;
    if (!(k > 0.5 && k < 2)) { // 刚打开，或者一下子铺满：差得太远，拉出来是糊的
      settle();
      return;
    }
    scene.classList.add('is-sizing');
    scene.style.setProperty('--k', k.toFixed(5));
    lay();
    settling = setTimeout(settle, 160);
  }

  /** 雾和水按 480 一段一段地铺：窗口在同一段里怎么拖都够长，不用重铺 */
  function spread(w) {
    const want = Math.ceil(w / 480) * 480;
    if (want === stage) return;
    stage = want;
    for (const el of [scene, water]) el.style.setProperty('--stage', `${stage}px`);
  }

  function settle() {
    wide = span;
    spread(window.innerWidth);
    scene.classList.add('is-sizing');
    scene.style.setProperty('--wide', `${wide}px`);
    scene.style.setProperty('--k', '1');
    lay();
    void scene.offsetHeight; // 先让它落定，再放开过渡，不然山会自己慢慢挪一段
    scene.classList.remove('is-sizing');
  }
  window.addEventListener('resize', fit);

  let sway = 0;
  let clock = 0; // 画到哪一刻了
  function tick() {
    // 按钟走、不按次数走：定时器早一点晚一点，速度都不变
    const cel = 1000 / FPS.near;
    const cels = Math.min(FPS.near, Math.round((performance.now() - clock) / cel));
    if (cels < 1) return;
    clock = cels < FPS.near ? clock + cels * cel : performance.now();
    const dt = cels / FPS.near;
    row(dt);
    flyGeese(dt);
    if (widget.classList.contains('is-clear')) {
      sway += dt;
      boat.style.rotate = `${(Math.sin(sway * 1.4) * 1.6).toFixed(2)}deg`;
    }
    drift += dt;
    for (const h of hills) h.x = (h.x + h.speed * dt) % h.tile;
    lay();
    for (const m of mists) {
      m.x = (m.x + m.speed * dt) % MIST_TILE;
      m.el.style.transform = `translate3d(${-m.x.toFixed(2)}px, 0, 0)`;
    }
    for (const w of waves) {
      w.x = (w.x + w.speed * dt) % WAVE_TILE;
      w.el.style.transform = `translate3d(${-w.x.toFixed(2)}px, ${(Math.sin(drift * 0.5 + w.lift) * 0.8).toFixed(1)}px, 0)`;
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
    if (!pace) clock = performance.now(); // 停过再走，接着原来的地方，不补课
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
  fit();
  sync();
})();
