/**
 * 检查新版：版本号怎么比、什么时候提醒，在 app/ 目录下运行：
 *   node ui-tests/update.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/update.test.js
 */
/* global load, print */
const print_ = typeof print === 'function' ? print : console.log;
if (typeof load === 'function') load('ui/update.js');
const U = typeof require === 'function' ? require('../ui/update.js') : globalThis.TodotUpdate;

let ok = 0;
const bad = [];
function is(name, got, want) {
  if (JSON.stringify(got) === JSON.stringify(want)) ok += 1;
  else bad.push(`${name}\n   得到 ${JSON.stringify(got)}\n   该是 ${JSON.stringify(want)}`);
}

// 认版本号
is('带 v', U.parse('v0.3.1'), [0, 3, 1]);
is('不带 v', U.parse(' 1.20.3 '), [1, 20, 3]);
for (const t of ['', null, undefined, 'v1.2', '1.2.3.4', 'v1.2.3-beta', 'latest', '1.2.x', '../1.2.3']) is(`不认 ${t}`, U.parse(t), null);

// 比大小：按数字，不按字
for (const [a, b, want] of [
  ['0.3.2', '0.3.1', true],
  ['0.4.0', '0.3.9', true],
  ['1.0.0', '0.99.99', true],
  ['0.10.0', '0.9.0', true],
  ['0.3.1', '0.3.1', false],
  ['0.3.0', '0.3.1', false],
  ['0.9.9', '1.0.0', false],
  ['v0.3.2', '0.3.1', true],
  ['乱的', '0.3.1', false],
  ['0.3.2', '', false],
]) is(`${a} 比 ${b} 新`, U.isNewer(a, b), want);

// 提不提醒
is('有新版', U.shouldTell('0.4.0', '0.3.1', ''), true);
is('说过这版不用提醒', U.shouldTell('0.4.0', '0.3.1', '0.4.0'), false);
is('再下一版照样提醒', U.shouldTell('0.4.1', '0.3.1', '0.4.0'), true);
is('还没问到', U.shouldTell('', '0.3.1', ''), false);

// 网址自己拼
is('发布页', U.pageOf('0.4.0'), 'https://github.com/Astroline-kamu/TODOT-/releases/tag/v0.4.0');
is('版本号不对就去最新那页', U.pageOf('x/../../evil'), 'https://github.com/Astroline-kamu/TODOT-/releases/latest');

// 一天一次
const H = 60 * 60 * 1000;
const now = 1.8e12;
is('没问成过', U.isDue(0, now), true);
is('刚问过', U.isDue(now - H, now), false);
is('满一天', U.isDue(now - 24 * H, now), true);
is('系统时间被往回调', U.isDue(now + H, now), true);

bad.forEach((b) => print_(`✗ ${b}`));
print_(`${ok} 通过，${bad.length} 失败`);
if (bad.length) throw new Error('update 测试未通过');
