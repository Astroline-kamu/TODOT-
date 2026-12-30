/*
 * Copyright (c) 2026 Niyredra All rights reserved.
 *
 * @date: 12/30/2026, 02:06 PM
 * @author: Niyredra <Astroline_kamu@outlook.com>
 *
 * https://niyredra.com
 *
 * 在下Niyredra，全宇宙最凶狠的龙！
 * 嗷～
 *
 */

/**
 * 代码块上色的测试，在 app/ 目录下运行：
 *   node ui-tests/codetint.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/codetint.test.js
 */
/* global load, print */
const inNode = typeof require === 'function' && typeof process !== 'undefined';
if (!inNode) load('ui/codetint.js');
const C = inNode ? require('../ui/codetint.js') : globalThis.TodotCodeTint;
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

/** 每行写成 “类型:字 | 类型:字” */
function rows(lang, text, ...want) {
  const lines = text.split('\n');
  const got = C.paint(lines, lang).map((r, i) => r.map((t) => `${t.type}:${lines[i].slice(t.from, t.to)}`).join(' | '));
  check(`${lang || '没写语言'} ${JSON.stringify(text)}`, got, want);
}

// ---- 各家语言 ----
rows('js', 'const a = 6 / 2 / 1; // 除', 'kw:const | num:6 | num:2 | num:1 | com:// 除');
rows('js', 'let re = /a[/]b"/gi', 'kw:let | str:/a[/]b"/gi');
rows('js', 's = `x ${a}\n还在里面`;', 'str:`x ${a}', 'str:还在里面`');
rows('js', '/* 块\n注释 const */ go(null, MAX_LEN)', 'com:/* 块', 'com:注释 const */ | fn:go | num:null | num:MAX_LEN');
rows('js', 'a.default(1)', 'fn:default | num:1');
rows('js', "x = 'if' + \"// 不是注释\"", "str:'if' | str:\"// 不是注释\"");
rows('js', "x = '没写完\nconst b", "str:'没写完", 'kw:const');
rows('ts', 'type Id = string', 'kw:type | type:Id | kw:string');
rows('java', '@Override\npublic List<String> rows(int n) { return null; }', 'type:@Override', 'kw:public | type:List | type:String | fn:rows | kw:int | kw:return | num:null');
rows('python', 'def f(x):\n    """多行\n    if 不算"""\n    return f"a{x}" # 完', 'kw:def | fn:f', 'str:"""多行', 'str:    if 不算"""', 'kw:return | str:f"a{x}" | com:# 完');
rows('rust', "fn main<'a>(x: &'a str) { let c = 'x'; println!(1) }", "kw:fn | type:'a | type:'a | kw:str | kw:let | str:'x' | fn:println! | num:1");
rows('sql', "select count(*) FROM `t` where a='x' -- 注", "kw:select | fn:count | kw:FROM | type:`t` | kw:where | str:'x' | com:-- 注");
rows('json', '{"a": [1, -2.5, true], "b": "c: d"}', 'prop:"a" | num:1 | num:-2.5 | num:true | prop:"b" | str:"c: d"');
rows('yaml', 'name: test # 注\n  - ver: 1.2\nurl: http://a.com/#x', 'prop:name | com:# 注', 'prop:ver | num:1.2', 'prop:url');
rows('toml', '[a.b]\nk = "v" # c', 'type:[a.b]', 'prop:k | str:"v" | com:# c');
rows('css', '.a:hover, #b { color: #fff; margin: -2px }', 'type:.a | type:#b | prop:color | num:#fff | prop:margin | num:-2px');
rows('html', '<p class="a">他说"好"</p>', 'kw:<p | prop:class | str:"a" | kw:> | kw:</p | kw:>');
rows('vue', '<script>\nconst a = 1\n</script>', 'kw:<script | kw:>', 'kw:const | num:1', 'kw:</script | kw:>');
rows('diff', '--- a\n@@ -1 +1 @@\n-旧\n+新\n 不变', 'com:--- a', 'type:@@ -1 +1 @@', 'del:-旧', 'add:+新', '');
rows('bash', '$ git commit -m "x" && npm run dev # 完', 'fn:git | prop:-m | str:"x" | fn:npm | com:# 完');
rows('bash', 'FOO=1 sudo ls -la | grep "$HOME"', 'type:FOO | num:1 | fn:sudo | fn:ls | prop:-la | fn:grep | str:"$HOME"');
rows('sh', 'curl https://a.com/#top', 'fn:curl');
rows('ps1', 'Get-ChildItem -Path $env:TEMP # 注', 'fn:Get-ChildItem | prop:-Path | type:$env:TEMP | com:# 注');

// ---- 认语言 ----
const lang = (name, text, want) => check(`langOf ${name} ${JSON.stringify(text)}`, C.langOf(name, text), want);
lang('JavaScript', '', 'js');
lang('ts {1,3}', '', 'ts');
lang('C++', '', 'c');
lang('text', 'const a = 1', '');
lang('log', 'const a = 1', '');
lang('constructor', '', '');
lang('', 'const a = () => 1', 'js');
lang('', 'interface A { b: string }\nconst x: A = y', 'ts');
lang('', '{"a": 1}', 'json');
lang('', '[1, 2]', 'json');
lang('', 'SELECT * FROM t', 'sql');
lang('', 'npm install\ngit push origin main', 'shell');
lang('', 'def f(a):\n    return 1', 'python');
lang('', 'public class A {\n  private int b = 1;\n}', 'java');
lang('', '<div>\n</div>', 'html');
lang('', '.a { color: red }', 'css');
lang('', 'fn main() {\n}', 'rust');
lang('', 'name: a\nver: 1', 'yaml');
lang('', '随便写的一段话\n第二行，没什么特别的。', '');
lang('', 'for example:\nif you want this:', '');
lang('', 'INFO 12:00 started\nWARN x', '');
lang('', '', '');

// ---- 不改字、不越界、不卡 ----
check('空的一段', C.paint([], 'js'), []);
check('空行', C.paint(['', ''], 'js'), [[], []]);
check('太长就不上色', C.paint(['a = 1 '.repeat(30000)], 'js'), [[]]);
check('一行里截数有上限', C.paint([`[${'1,'.repeat(3000)}1]`], 'json')[0].length, 600);
const NASTY = ['"', '/', 'a', '- ', '<a ', "'''", '\\', 'a:', '[', ' ', '{', '`', '#', '$', '(', '//*'];
for (const name of ['js', 'java', 'python', 'rust', 'sql', 'bash', 'ps1', 'json', 'yaml', 'toml', 'css', 'html', 'diff', '']) {
  for (const bit of NASTY) {
    const row = bit.repeat(Math.floor(20000 / bit.length));
    const t = Date.now();
    const [got] = C.paint([row], name);
    const ms = Date.now() - t;
    const tidy = got.every((x, i) => x.to > x.from && x.to <= row.length && (!i || x.from >= got[i - 1].to));
    check(`${name} 两万个 ${bit}：不重叠、不卡`, [tidy, ms < 500], [true, true]);
  }
}

log(`${passed} 通过，${failed} 失败`);
if (failed) throw new Error('codetint 测试未通过');
