/** 屏边墨痕：只管画；鼠标碰没碰到、往哪儿拖，由 edge.rs / edge_win.rs 看着 */
(() => {
  'use strict';
  const slip = document.getElementById('slip');
  const left = document.getElementById('left');
  const pad = (n) => String(n).padStart(2, '0');

  async function draw() {
    const now = new Date();
    slip.style.setProperty('--day', `${((now.getHours() * 60 + now.getMinutes()) / 14.4).toFixed(1)}%`);
    const st = await window.__TAURI__.core.invoke('get_state').catch(() => null);
    if (!st) return;
    document.documentElement.dataset.theme = st.settings.theme === 'graphite' ? 'graphite' : 'ceramic';
    const stamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}T${pad(now.getHours())}:${pad(now.getMinutes())}`;
    const open = st.items.filter((x) => !x.done);
    left.textContent = Math.min(99, open.length);
    slip.classList.toggle('is-clear', open.length === 0);
    slip.classList.toggle('is-late', open.some((x) => x.dueAt && x.dueAt.slice(0, 16) <= stamp));
  }

  // 每次把它摆出来时带上贴的是哪条边；清单有变动时不带
  window.__todotMark = (edge, animate = true) => {
    if (edge) {
      slip.dataset.edge = edge;
      if (animate) {
        slip.classList.remove('is-in');
        void slip.offsetWidth;
        slip.classList.add('is-in');
      }
    }
    draw();
  };

  window.__todotHeld = (on) => slip.classList.toggle('is-held', on);

  slip.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    window.__TAURI__?.core?.invoke('begin_mark_drag').catch(() => {});
  });

  slip.dataset.edge = window.__todotEdge || 'right';
  setInterval(() => { if (!document.hidden) draw(); }, 60_000);
  draw();
})();
