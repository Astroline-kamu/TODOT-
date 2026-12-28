/**
 * 快捷键识别和撞键判断的测试，在 app/ 目录下运行：
 *   node ui-tests/keys.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/keys.test.js
 */
/* global load, print */
const inNode = typeof require === 'function' && typeof process !== 'undefined';
if (!inNode) load('ui/keys.js');
const K = inNode ? require('../ui/keys.js') : globalThis.TodotKeys;
const log = inNode ? console.log : print;

let failed = 0;
let passed = 0;
function check(name, actual, expected) {
  if (actual === expected) {
    passed += 1;
  } else {
    failed += 1;
    log(`✗ ${name}\n    期望 ${JSON.stringify(expected)}\n    实际 ${JSON.stringify(actual)}`);
  }
}

/** 'ctrl shift KeyA' 这样写一次按键 */
function press(text) {
  const parts = text.split(' ');
  const on = (m) => parts.includes(m);
  return { code: parts[parts.length - 1], ctrlKey: on('ctrl'), altKey: on('alt'), shiftKey: on('shift'), metaKey: on('meta') };
}
const MAC = true;
const WIN = false;

// ---- 按下的是什么 ----
const seen = (text, mac, global, want) => check(`${text} ${mac ? 'mac' : 'win'} ${global ? '全局' : '窗口'}`, K.fromEvent(press(text), mac, global), want);
seen('ctrl shift Space', WIN, true, 'Ctrl+Shift+Space');
seen('shift ctrl alt meta KeyK', MAC, true, 'Ctrl+Alt+Shift+Super+K');
seen('ctrl KeyF', WIN, false, 'Mod+F');
seen('meta KeyF', MAC, false, 'Mod+F');
seen('ctrl KeyF', MAC, false, 'Mod+F');
seen('meta KeyF', WIN, false, 'Super+F');
seen('ctrl shift Enter', WIN, false, 'Mod+Shift+Enter');
seen('ctrl shift NumpadEnter', WIN, false, 'Mod+Shift+Enter');
seen('alt ArrowUp', WIN, true, 'Alt+Up');
seen('F8', WIN, true, 'F8');
seen('ctrl Digit3', WIN, true, 'Ctrl+3');
seen('ctrl ControlLeft', WIN, true, '');
seen('ctrl shift ShiftLeft', MAC, false, '');
seen('ctrl IntlYen', WIN, true, '');

check('按中了', K.matches(press('meta KeyN'), 'Mod+N', MAC), true);
check('多按了 Shift 不算', K.matches(press('ctrl shift KeyN'), 'Mod+N', WIN), false);
check('停用的怎么按都不算', K.matches(press('ctrl KeyN'), '', WIN), false);
check('认不出的键不会撞上停用的', K.matches(press('ctrl IntlYen'), '', WIN), false);

// ---- 给人看的写法 ----
check('Mac 写法', K.label('Alt+Super+Slash', MAC), 'Option+Cmd+/');
check('Windows 写法', K.label('Alt+Super+Slash', WIN), 'Alt+Win+/');
check('窗口里的 Mod', K.label('Mod+Shift+Enter', MAC), 'Cmd+Shift+Enter');
check('停用的没得写', K.label('', WIN), '');

// ---- 眼下各按什么 ----
const base = K.current({});
for (const a of K.ACTIONS) check(`默认 ${a.id}`, base[a.id], a.preset);
const custom = K.current({ summonEnabled: false, summonHotkey: 'Alt+T', quickAddHotkey: 'F8', windowKeys: { search: '', newNote: 'Mod+J' } });
check('关掉的唤出', custom.summon, '');
check('改过的快速输入', custom.quickAdd, 'F8');
check('停用的搜索', custom.search, '');
check('改过的新一页', custom.newNote, 'Mod+J');
check('没动过的照旧', custom.noteToTodo, 'Mod+Shift+Enter');

// ---- 能不能用：写原因里该出现的字，空串是能用 ----
function verdict(id, combo, mac, want, keys = base) {
  const why = K.problem(id, combo, keys, mac);
  check(`${id} ← ${combo} ${mac ? 'mac' : 'win'}（${why || '能用'}）`, want ? why.includes(want) : why, want ? true : '');
}
for (const a of K.ACTIONS) {
  verdict(a.id, a.preset, MAC, '');
  verdict(a.id, a.preset, WIN, '');
}
verdict('summon', 'Alt+T', WIN, '');
verdict('summon', 'Alt+Super+T', MAC, '');
verdict('summon', 'F8', WIN, '');
verdict('summon', 'Shift+F8', WIN, '');
verdict('summon', 'Shift+A', WIN, '挡着打字');
verdict('search', 'Shift+Slash', MAC, '挡着打字');
verdict('summon', 'Ctrl+Space', WIN, '快速输入');
verdict('quickAdd', 'Ctrl+Shift+Space', MAC, '唤出 TODOT');
verdict('summon', 'Ctrl+F', WIN, '搜索');
verdict('summon', 'Ctrl+F', MAC, '搜索');
verdict('summon', 'Super+N', MAC, '记事开新的一页');
verdict('search', 'Mod+N', WIN, '记事开新的一页');
verdict('search', 'Mod+Space', WIN, '快速输入');
verdict('search', 'Mod+J', WIN, '');
verdict('search', 'Alt+J', WIN, '');
verdict('search', 'Mod+B', WIN, '粗体');
verdict('search', 'Mod+4', MAC, '翻页');
verdict('search', 'F2', WIN, '改名');
verdict('newNote', 'Mod+Shift+Left', WIN, '移光标');
verdict('search', 'Super+J', WIN, 'Win 键');
verdict('summon', 'Ctrl+C', WIN, '复制');
verdict('summon', 'Super+C', MAC, '复制');
verdict('summon', 'Ctrl+C', MAC, '');
verdict('summon', 'Alt+F4', WIN, 'Windows');
verdict('summon', 'Alt+Space', WIN, 'Windows');
verdict('summon', 'Alt+Space', MAC, '');
verdict('summon', 'Super+Tab', MAC, 'macOS');
verdict('newNote', 'Mod+W', MAC, 'macOS');
verdict('newNote', 'Mod+W', WIN, '');
verdict('summon', 'Ctrl+Home', MAC, '用不了');
verdict('summon', 'Ctrl+Home', WIN, '');
// 停用的那个让出来的组合，别人能拿去用
verdict('summon', 'Ctrl+Space', WIN, '', Object.assign({}, base, { quickAdd: '' }));

log(`${passed} 通过，${failed} 失败`);
if (failed) {
  throw new Error('keys 测试未通过');
}
