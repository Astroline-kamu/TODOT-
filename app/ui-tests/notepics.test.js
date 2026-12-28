/**
 * 记事本里的图：复制成 Markdown、贴回来、摆放的测试，在 app/ 目录下运行：
 *   node ui-tests/notepics.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/notepics.test.js
 */
/* global load, print */
const inNode = typeof require === 'function' && typeof process !== 'undefined';
if (!inNode) {
  load('ui/notetext.js');
  load('ui/notemark.js');
  load('ui/notepics.js');
}
const P = inNode ? require('../ui/notepics.js') : globalThis.TodotNotePics;
const log = inNode ? console.log : print;

let failed = 0;
let passed = 0;
function check(name, actual, expected) {
  const [a, e] = [JSON.stringify(actual), JSON.stringify(expected)];
  if (a === e) {
    passed += 1;
  } else {
    failed += 1;
    log(`✗ ${name}\n    期望 ${e}\n    实际 ${a}`);
  }
}

/** 第 at 行前面、盖到 until 行的一张图，每行当 25 高 */
const pic = (name, at, until = at, x = 0, top = at * 25 + 6) => ({ name, url: `u/${name}`, at, until, x, top });
const A = '![a](u/a)';
const B = '![b](u/b)';

// ---- 复制出去 ----
check('没有图就是原文', P.compose('一\n二', []), '一\n二');
check('插在两行中间', P.compose('一\n二', [pic('a', 1)]), `一\n\n${A}\n\n二`);
check('腾出来的空行收掉', P.compose('一\n\n\n\n\n二', [pic('a', 1, 5)]), `一\n\n${A}\n\n二`);
check('没盖住的空行留着', P.compose('一\n\n\n\n\n二', [pic('a', 1, 3)]), `一\n\n${A}\n\n\n二`);
check('盖住的字不能丢', P.compose('一\n二\n三', [pic('a', 1, 3)]), `一\n\n${A}\n\n二\n三`);
check('摆在字旁边，段落照旧隔开', P.compose('- 一\n\n二', [pic('a', 0, 3)]), `${A}\n\n- 一\n\n二`);
check('放在最上面', P.compose('一', [pic('a', 0)]), `${A}\n\n一`);
check('放在最下面', P.compose('一\n二', [pic('a', 2, 9)]), `一\n二\n\n${A}`);
check('整页只有图', P.compose('', [pic('a', 0, 1)]), A);
check('图在空行里，光标在下一行', P.compose('\n\n\n', [pic('a', 0, 3)]), `${A}\n`);
check('并排的写一行，从左到右', P.compose('一\n二', [pic('b', 1, 1, 90, 33), pic('a', 1, 1, 0, 38)]), `一\n\n${A} ${B}\n\n二`);
check('一上一下各成一段', P.compose('一\n二', [pic('b', 1, 1, 0, 80), pic('a', 1, 1, 50, 30)]), `一\n\n${A}\n\n${B}\n\n二`);
check('列表中间跟着缩进', P.compose('1. 一\n2. 二', [pic('a', 1)]), `1. 一\n\n   ${A}\n\n2. 二`);
check('打勾的只缩到方框', P.compose('  - [ ] 一\n  - [ ] 二', [pic('a', 1)]), `  - [ ] 一\n\n    ${A}\n\n  - [ ] 二`);
check('列表后面不缩进', P.compose('- 一\n正文', [pic('a', 1)]), `- 一\n\n${A}\n\n正文`);
check('不拆代码', P.compose('```\na\n\nb\n```\n尾', [pic('a', 2, 3)]), `\`\`\`\na\n\nb\n\`\`\`\n\n${A}\n\n尾`);
check('不拆表格', P.compose('| a | b |\n| - | - |\n| 1 | 2 |', [pic('a', 1)]), `| a | b |\n| - | - |\n| 1 | 2 |\n\n${A}`);
check('只选了一段', P.compose('开头\n一二三\n\n四五六\n结尾', [pic('a', 2, 3)], 4, 9), `二三\n\n${A}\n\n四`);
check('名字里的方括号', P.link({ name: 'a [1]\n.png', url: 'u' }), '![a \\[1\\] .png](u)');
check('没名字', P.link({ name: '', url: 'u' }), '![图](u)');
check('光有图', P.links([pic('b', 3), pic('a', 1)]), `${A}\n\n${B}`);

// ---- 贴回来 ----
const own = (n) => `![x \\] y](file:///Users/z/a%20b/note_images/img_${n}.png)`;
check('别人的图不动', P.pull('一\n![x](https://a.com/note_images/a.png)\n二'), null);
check('没有图', P.pull('一\n二'), null);
check('夹在字中间的留着', P.pull(`看${own(1)}这个`), null);
check('拆开', P.pull(`一\n\n${own(1)}\n\n二`), [{ text: '一' }, { files: ['img_1.png'], text: own(1) }, { text: '二' }]);
check('并排', P.pull(`${own(1)} ${own(2)}`), [{ files: ['img_1.png', 'img_2.png'], text: `${own(1)} ${own(2)}` }]);
check('只收紧挨着的那一行空的', P.pull(`一\n\n\n${own(1)}\n\n\n二`).map((p) => p.text), ['一\n', own(1), '\n二']);
check('Windows 的换行和盘符', P.pull('![x](file:///D:/todot/note_images/img_9.jpg)\r\n\r\n二').map((p) => p.files || p.text), [['img_9.jpg'], '二']);
{
  const text = '一\n\n\n\n二';
  const item = { name: 'x', url: 'file:///d/note_images/img_7.png', at: 1, until: 4, x: 0, top: 31 };
  check('出去再回来', P.pull(P.compose(text, [item])).map((p) => p.files || p.text), ['一', ['img_7.png'], '二']);
}

// ---- 摆放 ----
check('小图原大', P.firstWidth(120, 80, 310, 400), 120);
check('大图收到一栏宽', P.firstWidth(2400, 1200, 310, 400), 310);
check('长图不高过大半屏', P.firstWidth(1000, 3000, 310, 300), 100);
check('再小也抓得住', P.firstWidth(4, 4, 310, 300), 24);
check('腾几行', [P.rowsFor(13, 25), P.rowsFor(14, 25), P.rowsFor(1, 25)], [1, 2, 1]);
const box = { x: 50, top: 100, width: 100, height: 50 };
const lim = { left: -11, right: 300, top: -9, width: 290 };
check('往右下拉', P.resize(box, 'se', 40, 0, lim), { width: 140, height: 70, x: 50, top: 100 });
check('竖着拉也算', P.resize(box, 'se', 0, 30, lim), { width: 160, height: 80, x: 50, top: 100 });
check('拽左上角，右下角不动', P.resize(box, 'nw', -20, 0, lim), { width: 120, height: 60, x: 30, top: 90 });
check('不出右边', P.resize(box, 'se', 999, 0, lim).width, 250);
check('不出左边', P.resize(box, 'sw', -999, 0, lim), { width: 161, height: 80.5, x: -11, top: 100 });
check('不出顶上', P.resize(box, 'ne', 0, -999, { ...lim, top: 90 }), { width: 120, height: 60, x: 50, top: 90 });
check('不会没了', P.resize(box, 'se', -999, 0, lim).width, 24);

log(`${passed} 通过，${failed} 失败`);
if (failed) {
  throw new Error('notepics 测试未通过');
}
