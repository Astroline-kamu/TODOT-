/**
 * 看图窗口的镜头怎么算，在 app/ 目录下运行：
 *   node ui-tests/camera.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/camera.test.js
 */
/* global load, print */
const print_ = typeof print === 'function' ? print : console.log;
if (typeof load === 'function') load('ui/camera.js');
const C = typeof require === 'function' ? require('../ui/camera.js') : globalThis.TodotCamera;

let ok = 0;
const bad = [];
const near = (a, b, e = 1e-6) => Math.abs(a - b) <= e;
function is(name, got, want) {
  const same = typeof want === 'number' ? near(got, want) : JSON.stringify(got) === JSON.stringify(want);
  if (same) ok += 1;
  else bad.push(`${name}\n   得到 ${JSON.stringify(got)}\n   该是 ${JSON.stringify(want)}`);
}

const stage = { w: 1000, h: 800 };
const pic = { w: 2000, h: 1000 };

// 摆正
const cam = C.fit(pic, stage, 50);
is('大图缩到放得下', cam, { x: 1000, y: 500, k: 0.45 });
is('小图不撑大', C.fit({ w: 40, h: 40 }, stage).k, 1);
is('摆正后整张看得见', C.whole(cam, pic, stage), true);
is('摆正后居中', C.rect(cam, pic, stage), { left: 50, top: 175, w: 900, h: 450 });

// 放大时指针底下那一点不动
const under = (c, p) => [c.x + (p.x - stage.w / 2) / c.k, c.y + (p.y - stage.h / 2) / c.k];
const p = { x: 300, y: 300 };
let c = cam;
const [ix, iy] = under(c, p);
for (let i = 0; i < 80; i += 1) c = C.zoom(c, 1.6, p, pic, stage);
is('放大八十下，横着没漂', near(under(c, p)[0], ix, 1e-6), true);
is('放大八十下，竖着没漂', near(under(c, p)[1], iy, 1e-6), true);
is('能放到一万亿倍以上', c.k >= 1e12, true);
is('放大后不是整张', C.whole(c, pic, stage), false);
const one = C.cells(c, pic, stage);
is('放到顶时眼前只剩一格', one.x1 - one.x0 <= 2 && one.y1 - one.y0 <= 2, true);
for (let i = 0; i < 200; i += 1) c = C.zoom(c, 0.5, p, pic, stage);
is('缩到最小还剩一粒', C.rect(c, pic, stage).w, 24);
const r = C.rect(c, pic, stage);
is('缩到最小也还在画面里', r.left + r.w > 0 && r.left < stage.w && r.top + r.h > 0 && r.top < stage.h, true);

// 拖
is('往右拖，镜头往左', C.pan({ x: 1000, y: 500, k: 2 }, 100, 0, pic, stage), { x: 950, y: 500, k: 2 });
const far = C.rect(C.pan({ x: 1000, y: 500, k: 1 }, 99999, 0, pic, stage), pic, stage);
is('拖不出画面：留一角', far.left, stage.w - 48);

// 看得见哪几格
is('看得见的格子', C.cells({ x: 10, y: 10, k: 100 }, pic, stage), { x0: 5, x1: 15, y0: 6, y1: 14 });
is('边上的格子不越界', C.cells({ x: 0, y: 0, k: 100 }, pic, stage), { x0: 0, x1: 5, y0: 0, y1: 4 });

// 小地图
const map = { w: 200, h: 100 };
is('整张都在时框住全图', C.frame(cam, pic, stage, map), { left: 0, top: 0, w: 200, h: 100 });
is('放大一倍时框一半', C.frame({ x: 1000, y: 500, k: 1 }, pic, stage, map), { left: 50, top: 10, w: 100, h: 80 });
is('放得再大也留个记号', C.frame({ x: 1000, y: 500, k: 1e9 }, pic, stage, map), { left: 95.5, top: 45.5, w: 9, h: 9 });
is('记号不出小地图', C.frame({ x: 2000, y: 0, k: 1e9 }, pic, stage, map), { left: 191, top: 0, w: 9, h: 9 });

// 写成字
for (const [k, want] of [[0.034, '3.4%'], [0.45, '45%'], [1, '100%'], [12.5, '1250%'], [100, '100 倍'], [2345, '2345 倍'], [12000, '1.2 万倍'], [3.2e8, '3.2 亿倍'], [1e13, '10 万亿倍']]) is(`${k}`, C.label(k), want);

bad.forEach((b) => print_(`✗ ${b}`));
print_(`${ok} 通过，${bad.length} 失败`);
if (bad.length) throw new Error('camera 测试未通过');
