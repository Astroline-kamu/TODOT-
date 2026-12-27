/**
 * 记事本列表手感测试，在 app/ 目录下运行：
 *   node ui-tests/notetext.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/notetext.test.js
 */
/* global load, print */
const inNode = typeof require === 'function' && typeof process !== 'undefined';
if (!inNode) load('ui/notetext.js');
const T = inNode ? require('../ui/notetext.js') : globalThis.TodotNoteText;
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

// 用 | 标光标，两个 | 标选区
function state(marked) {
  const start = marked.indexOf('|');
  const rest = marked.slice(0, start) + marked.slice(start + 1);
  const end = rest.indexOf('|');
  return end < 0 ? { text: rest, start, end: start } : { text: rest.slice(0, end) + rest.slice(end + 1), start, end };
}
function show(s) {
  if (!s) return null;
  const { text, start, end } = s;
  return start === end ? `${text.slice(0, start)}|${text.slice(start)}` : `${text.slice(0, start)}|${text.slice(start, end)}|${text.slice(end)}`;
}
const run = (fn, from, to, ...args) => check(`${fn} ${JSON.stringify(from)}`, show(T[fn](state(from), ...args)), to);

// ---- 回车续行 ----
run('enter', '- 买菜|', '- 买菜\n- |');
run('enter', '* 买菜|', '* 买菜\n* |');
run('enter', '• 买菜|', '• 买菜\n• |');
run('enter', '1. 买菜|', '1. 买菜\n2. |');
run('enter', '9) 买菜|', '9) 买菜\n10) |');
run('enter', '1、买菜|', '1、买菜\n2、|');
run('enter', '1）买菜|', '1）买菜\n2）|');
run('enter', '（1）买菜|', '（1）买菜\n（2）|');
run('enter', '- [ ] 买菜|', '- [ ] 买菜\n- [ ] |');
run('enter', '- [x] 买菜|', '- [x] 买菜\n- [ ] |');
run('enter', '1. [x] 买菜|', '1. [x] 买菜\n2. [ ] |');
run('enter', '> 引一句|', '> 引一句\n> |');
run('enter', '  - 里层|', '  - 里层\n  - |');
// 从中间断开，后半截归下一条
run('enter', '- 买菜| 做饭', '- 买菜\n- |做饭');
run('enter', '- 买|菜做|饭', '- 买\n- |饭');
// 中间插一条，后面顺着往下挪
run('enter', '1. 甲|\n2. 乙\n3. 丙', '1. 甲\n2. |\n3. 乙\n4. 丙');
run('enter', '1. 甲|\n   - 细节\n2. 乙', '1. 甲\n2. |\n   - 细节\n3. 乙');
run('enter', '8、甲|\n9、乙', '8、甲\n9、|\n10、乙');
// 原本就断了号、或另起的一段，不去动它
run('enter', '1. 甲\n2. 乙|\n4. 丁', '1. 甲\n2. 乙\n3. |\n4. 丁');
run('enter', '1. 甲|\n\n2. 另一段', '1. 甲\n2. |\n\n2. 另一段');
run('enter', '1. 甲|\n1. 乙', '1. 甲\n2. |\n1. 乙');
// 空的再按一次就退出来
run('enter', '- 买菜\n- |', '- 买菜\n|');
run('enter', '- [ ] |', '|');
run('enter', '1. 甲\n2. |', '1. 甲\n|');
run('enter', '- 甲\n  - 乙\n  - |', '- 甲\n  - 乙\n- |');
run('enter', '1. 甲\n   1. 乙\n   2. |', '1. 甲\n   1. 乙\n2. |');
// 不是列表的，不插手
run('enter', '普通一行|', null);
run('enter', '|- 买菜', null);
run('enter', '-|', null);
run('enter', '1.5 倍|', null);
run('enter', '5、6 月去|', null);
run('enter', '2026. 计划|', null);
run('enter', '---|', null);
run('enter', '-5 度|', null);
// 段落缩进跟着走，中文全角空格也算
run('enter', '　　起头|', '　　起头\n　　|');
run('enter', '  |', null);

// ---- 缩进 ----
run('indent', '- 甲\n- 乙|', '- 甲\n  - 乙|', false);
run('indent', '1. 甲\n2. 乙|\n3. 丙', '1. 甲\n   1. 乙|\n2. 丙', false);
run('indent', '1. 甲\n   1. 乙\n2. 丙|', '1. 甲\n   1. 乙\n   2. 丙|', false);
run('indent', '- 甲\n- |乙\n  - 乙一', '- 甲\n  - |乙\n    - 乙一', false);
run('indent', '- |甲\n- 乙|', '  - |甲\n  - 乙|', false);
run('indent', '一行字|', '一行字  |', false);
run('indent', '|甲\n乙|', '|  甲\n  乙|', false);
run('indent', '- 甲\n  - 乙|', '- 甲\n- 乙|', true);
run('indent', '1. 甲\n   1. 乙|\n2. 丙', '1. 甲\n2. 乙|\n3. 丙', true);
run('indent', '- 甲|', '- 甲|', true);
run('indent', '    字|', '  字|', true);

// ---- 退格 ----
run('backspace', '- |买菜', '|买菜');
run('backspace', '  - [ ] |买菜', '  |买菜');
run('backspace', '- 买|菜', null);
run('backspace', '1、|', null);
run('backspace', '- |买|菜', null);

// ---- 挪行 ----
run('move', '甲\n乙|', '乙|\n甲', -1);
run('move', '1. 甲\n2. 乙|\n3. 丙', '1. 乙|\n2. 甲\n3. 丙', -1);
run('move', '1. 甲|\n2. 乙', '1. 乙\n2. 甲|', 1);
run('move', '|甲\n乙|\n丙', '丙\n|甲\n乙|', 1);
run('move', '|甲\n乙', '|甲\n乙', -1);
run('move', '|甲\n|乙\n丙', '乙\n|甲|\n丙', 1);

// ---- 打勾 ----
run('check', '- [ ] 买菜|', '- [x] 买菜|');
run('check', '- [x] 买菜|', '- [ ] 买菜|');
run('check', '- [X] 买菜|', '- [ ] 买菜|');
run('check', '买菜|', '- [ ] 买菜|');
run('check', '- 买菜|', '- [ ] 买菜|');
run('check', '2. 买菜|', '2. [ ] 买菜|');
run('check', '|', '- [ ] |');
run('check', '|- [ ] 甲\n- [x] 乙|', '|- [x] 甲\n- [x] 乙|');
run('check', '|- [x] 甲\n- [x] 乙|', '|- [ ] 甲\n- [ ] 乙|');
check('点中方框', show(T.clickBox('- [ ] 买菜', 3)), '- [|x] 买菜');
check('点在字上', T.clickBox('- [ ] 买菜', 6), null);
check('点在方框外沿', T.clickBox('- [ ] 买菜', 2), null);

// ---- 整行换列表 ----
run('list', '|甲\n乙\n\n丙|', '|1. 甲\n2. 乙\n\n1. 丙|', 'number');
run('list', '甲|', '- 甲|', 'bullet');
run('list', '- 甲|', '甲|', 'bullet');
run('list', '|- 甲\n- 乙|', '|1. 甲\n2. 乙|', 'number');
run('list', '1. 甲\n乙|', '1. 甲\n2. 乙|', 'number');
run('list', '|- [x] 甲\n乙|', '|- [x] 甲\n- [ ] 乙|', 'box');
run('list', '- [ ] 甲|', '- 甲|', 'bullet');

// ---- 取名、去记号 ----
check('标题取名', T.nameFrom('\n# 周会纪要\n内容'), '周会纪要');
check('列表取名', T.nameFrom('- [ ] 给阳台的花浇水再顺路买点土'), '给阳台的花浇水再顺路');
check('表情不切半', T.nameFrom('一二三四五六七八九🐉尾巴'), '一二三四五六七八九🐉');
check('没字不取', T.nameFrom('- \n\n  '), '');
check('转待办去记号', T.plain('  3、交报告 '), '交报告');

// ---- 撤销 ----
{
  const at = (marked) => state(marked);
  const h = new T.History(at('|'));
  h.push(at('甲|'), 'insertText', 100);
  h.push(at('甲乙|'), 'insertText', 300);
  h.push(at('甲乙丙|'), 'insertText', 5000);
  h.push(at('甲乙丙\n- |'));
  check('撤列表', show(h.step(true)), '甲乙丙|');
  check('隔久了另算一步', show(h.step(true)), '甲乙|');
  check('连着打算一步', show(h.step(true)), '|');
  check('撤到头', h.step(true), null);
  check('重做', show(h.step(false)), '甲乙|');
  h.push(at('甲乙！|'), 'insertText', 5100);
  check('改过就没有重做', h.step(false), null);
  h.caret(0, 0);
  h.push(at('头|甲乙！'), 'insertText', 5200);
  check('光标挪开过另算一步', show(h.step(true)), '|甲乙！');
}

log(`${passed} 通过，${failed} 失败`);
if (failed) {
  throw new Error('notetext 测试未通过');
}
