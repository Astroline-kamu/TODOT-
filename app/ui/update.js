/**
 * 看看有没有新版：只向 GitHub 问最新正式版的版本号，不下载、不替换，去不去下由人点。
 * 除了这一个请求，TODOT 不联网。
 */
(function (root) {
  'use strict';

  const REPO = 'Astroline-kamu/TODOT-';
  const LATEST = `https://api.github.com/repos/${REPO}/releases/latest`;
  const DAY = 24 * 60 * 60 * 1000;

  /** 'v0.3.1' -> [0, 3, 1]；不是三段数字的一律不认 */
  function parse(tag) {
    const m = /^v?(\d{1,5})\.(\d{1,5})\.(\d{1,5})$/.exec(String(tag || '').trim());
    return m ? m.slice(1).map(Number) : null;
  }

  function isNewer(candidate, current) {
    const a = parse(candidate);
    const b = parse(current);
    if (!a || !b) return false;
    const i = a.findIndex((n, k) => n !== b[k]);
    return i >= 0 && a[i] > b[i];
  }

  /** 发布页地址自己拼，不用对方回的网址 */
  function pageOf(version) {
    const v = parse(version);
    return v
      ? `https://github.com/${REPO}/releases/tag/v${v.join('.')}`
      : `https://github.com/${REPO}/releases/latest`;
  }

  /** 最新正式版的版本号，如 '0.4.0'；连不上、超时、回的东西不对都会抛错 */
  async function latest(timeout = 15000) {
    const abort = new AbortController();
    const timer = setTimeout(() => abort.abort(), timeout);
    try {
      const res = await fetch(LATEST, {
        cache: 'no-cache',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        signal: abort.signal,
      });
      if (!res.ok) throw new Error(`GitHub ${res.status}`);
      const v = parse((await res.json()).tag_name);
      if (!v) throw new Error('没看懂 GitHub 回的版本号');
      return v.join('.');
    } finally {
      clearTimeout(timer);
    }
  }

  /** 要不要在清单上提一句：真比现在的新，而且没说过这一版不用提醒 */
  function shouldTell(version, current, skipped) {
    return isNewer(version, current) && version !== skipped;
  }

  /** 离上次问成满一天了没有；从没问成过就算到点 */
  function isDue(askedAt, now) {
    return !askedAt || now - askedAt >= DAY || now < askedAt;
  }

  const api = { parse, isNewer, pageOf, latest, shouldTell, isDue };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotUpdate = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
