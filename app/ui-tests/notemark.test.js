/**
 * 记事本认 Markdown 的测试，在 app/ 目录下运行：
 *   node ui-tests/notemark.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/notemark.test.js
 */
/* global load, print */
const inNode = typeof require === 'function' && typeof process !== 'undefined';
if (!inNode) {
  load('ui/notetext.js');
  load('ui/notemark.js');
}
const M = inNode ? require('../ui/notemark.js') : globalThis.TodotNoteMark;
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

// ---- 一行里的格式：写成 “类型:去掉记号后的字” ----
function spans(text) {
  return M.inline(text).map((s) => {
    let from = s.from;
    let shown = '';
    for (const [a, b] of s.marks) {
      shown += text.slice(from, a);
      from = b;
    }
    return `${s.type}:${shown + text.slice(from, s.to)}`;
  });
}
const inline = (text, ...want) => check(`inline ${text}`, spans(text), want);

inline('平平常常一句话');
inline('这是**重点**两个字', 'strong:重点');
inline('**重点：**后面接着写', 'strong:重点：');
inline('前面**“引号”**后面', 'strong:“引号”');
inline('__也是粗体__', 'strong:也是粗体');
inline('*斜体*和_斜体_', 'em:斜体', 'em:斜体');
inline('***又粗又斜***', 'em:**又粗又斜**', 'strong:又粗又斜');
inline('**粗里*有斜*的**', 'strong:粗里*有斜*的', 'em:有斜');
inline('**甲***乙*', 'strong:甲', 'em:乙');
inline('**甲**乙**丙**', 'strong:甲', 'strong:丙');
inline('*甲**乙**丙*', 'em:甲**乙**丙', 'strong:乙');
inline('~~划掉~~ ==标亮==', 'strike:划掉', 'mark:标亮');
inline('`let a = **b**`', 'code:let a = **b**');
inline('``里面有 ` 一撇``', 'code:里面有 ` 一撇');
// 这些不是格式
inline('5*3=15，2*4=8');
inline('a==b 和 c==d');
inline('snake_case_name');
inline('** 两边有空格 **');
inline('只有一半 **没收尾');
inline('只有一撇 ` 没收尾');
inline('~一个波浪~');
inline('\\*不是斜体\\*', 'escape:*', 'escape:*');
// 链接
inline('看[这里](https://a.com/b)吧', 'link:这里');
check('链接地址', M.inline('看[这里](https://a.com/b "标题")吧')[0].url, 'https://a.com/b');
check('地址里带括号', M.inline('[维基](https://a.com/x_(y))')[0].url, 'https://a.com/x_(y)');
inline('[**粗**的链接](https://a.com)', 'link:**粗**的链接', 'strong:粗');
inline('![图](a.png)', 'link:图');
inline('[ ] 空方框');
inline('[没有地址]');
check('光秃秃的网址', M.inline('见 https://a.com/b?x=1，然后')[0].url, 'https://a.com/b?x=1');
check('句号不算网址', M.inline('go https://a.com.')[0].url, 'https://a.com');
check('外面的括号不算网址', M.inline('(见 https://a.com/b)')[0].url, 'https://a.com/b');
check('尖括号里的网址', M.inline('<https://a.com>')[0].url, 'https://a.com');
inline('**https://a.com**', 'strong:https://a.com', 'link:https://a.com');

// ---- 分块 ----
const kinds = (text) => M.blocks(text.split('\n')).map((b) => b.kind + (b.level || '') + (b.kind === 'list' ? b.depth : '')).join(' ');
const block = (text, want) => check(`blocks ${JSON.stringify(text)}`, kinds(text), want);
block('# 一\n## 二\n###### 六\n####### 七\n#标签', 'h1 h2 h6 p p');
block('- 甲\n  - 乙\n    - 丙\n  - 丁\n- 戊', 'list0 list1 list2 list1 list0');
block('1. 甲\n   - 乙\n\n   - 丙\n2. 丁\n话\n  - 戊', 'list0 list1 p list1 list0 p list0');
block('- [ ] 待办\n1、中文编号\n• 圆点', 'list0 list0 list0');
block('> 引用\n>紧挨着\n>> 两层', 'quote quote quote');
check('引用几层', M.blocks(['>> 两层'])[0].depth, 2);
block('上面\n---\n* * *\n- - -\n--', 'p hr hr hr p');
block('```js\nlet a\n# 不是标题\n```\n# 是标题', 'fence code code fence h1');
block('```\n没收尾\n- 不是列表', 'fence code code');
block('~~~\n```\n~~~\n正文', 'fence code fence p');
check('代码是什么语言', M.blocks(['```js', '```'])[0].group.lang, 'js');
block('| 甲 | 乙 |\n|---|---|\n| 1 | 2 |\n\n正文', 'table table table p p');
block('甲 | 乙\n:-- | --:\n1 | 2', 'table table table');
block('甲 | 乙\n---\n丙', 'p hr p');
block('| 甲 | 乙 |\n|---|', 'p p');
check('对齐', M.blocks(['a|b|c', ':-|:-:|-:'])[0].group.align, ['', 'center', 'right']);
const cut = (line) => M.cells(line).map(({ from, to }) => line.slice(from, to));
check('切格子', cut('| 甲 |  | `a|b` | c\\|d |'), ['甲', '', '`a|b`', 'c\\|d']);
check('没有外边的竖线', cut('甲 | 乙'), ['甲', '乙']);

// ---- 套记号：| 标光标，两个 | 标选区 ----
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
const wrap = (from, mark, to) => check(`wrap ${mark} ${JSON.stringify(from)}`, show(M.wrap(state(from), mark)), to);
wrap('一|二|三', '**', '一**|二|**三');
wrap('一**|二|**三', '**', '一|二|三');
wrap('一|**二**|三', '**', '一|二|三');
wrap('一| 二 |三', '**', '一| **二** |三');
wrap('一|二', '**', '一**|**二');
wrap('一**|**二', '**', '一|二');
wrap('**一|二**', '**', '一|二');
wrap('**|一|二**', '*', '***|一|*二**');
wrap('|- 甲\n- 乙|', '**', '|- **甲**\n- **乙|**');
wrap('- **|甲**\n- **乙|**', '**', '- |甲\n- 乙|');
wrap('- **|甲**\n- 乙|', '**', '- **|甲**\n- **乙|**');
check('link 选中的字', show(M.link(state('看|这里|吧'))), '看[这里](|)吧');
check('link 选中网址', show(M.link(state('|https://a.com|'))), '[|](https://a.com)');
check('link 没选字', show(M.link(state('看|'))), '看[|]()');

// ---- 只留字 ----
check('页名', M.clean('---\n## **周会**纪要'), '\n周会纪要');
check('列表和代码', M.clean('- [ ] 买`牛奶`\n```js\nlet a\n```'), '买牛奶\n\nlet a\n');
check('转待办带地址', M.clean('看[文档](https://a.com)再说', true), '看文档 https://a.com再说');

// ---- 自己上的颜色 ----
const tint = (from, hue, want) => {
  const next = M.tint(state(from), hue);
  check(`tint ${hue} ${from}`, next && show(next), want);
};
const hues = (text) => M.inline(text).filter((s) => s.type === 'hue').map((s) => `${s.hue}:${text.slice(s.marks[0][1], s.marks[1][0])}`);
check('认颜色', hues('先[浇水]{蓝}再[施**肥**]{绿}'), ['blue:浇水', 'green:施**肥**']);
check('颜色里能有链接', M.inline('[[字](https://a.com)]{红}').map((s) => s.type), ['hue', 'link']);
check('不认别的颜色', hues('[字]{紫} [字]{} [字] {红} []{红}'), []);
check('代码里不认', hues('`[字]{红}`'), []);
check('没人写的不猜', M.inline('正文：【空着】（估）待确认').length, 0);
tint('先|浇水|再说', 'red', '先[|浇水|]{红}再说');
tint('先[|浇水|]{红}再说', 'red', '先|浇水|再说');
tint('先|[浇水]{红}|再说', 'red', '先|浇水|再说');
tint('先[|浇水|]{红}再说', 'blue', '先[|浇水|]{蓝}再说');
tint('先[浇|水]{红}再|说', 'blue', '先[浇]{红}[|水再|]{蓝}说');
tint('|先[浇水]{红}再说|', 'green', '[|先浇水再说|]{绿}');
tint('[浇|两|遍水]{红}', 'red', '[浇]{红}|两|[遍水]{红}');
tint('[浇|两|遍水]{红}', 'blue', '[浇]{红}[|两|]{蓝}[遍水]{红}');
tint('先[浇|水]{红}再说', 'red', '先浇|水再说');
tint('先[浇|水]{红}再说', 'green', '先[浇|水]{绿}再说');
tint('先|再说', 'red', '先[|]{红}再说');
tint('先[|]{红}再说', 'red', '先|再说');
tint('先[|]{红}再说', 'green', '先[|]{绿}再说');
tint('|', 'blue', '[|]{蓝}');
tint('一| 二 |三', 'red', '一 [|二|]{红} 三');
tint('| |', 'red', null);
// 跟粗体、链接、代码搭着用
tint('**|重点|**', 'red', '[**|重点|**]{红}');
tint('[**|重点|**]{红}', 'red', '**|重点|**');
tint('**重|点**后|面', 'red', '**重[|点]{红}**[后|]{红}面');
tint('看[|文档|](https://a.com)', 'blue', '看[[|文档|](https://a.com)]{蓝}');
tint('看[文|档|](https://a.com)', 'blue', '看[文[|档|]{蓝}](https://a.com)');
tint('敲 `git |pull|` 就行', 'green', '敲 [|`git pull`|]{绿} 就行');
tint('见 https://a.c|om| 吧', 'red', '见 [|https://a.com|]{红} 吧');
tint('|甲]乙|', 'red', '[|甲]{红}][乙|]{红}');
tint('|甲[乙]丙|', 'red', '[|甲[乙]丙|]{红}');
tint('C:\\|用户|\\文档', 'red', 'C:[\\|用户|]{红}\\文档');
tint('|C:\\用户\\|文档', 'red', '[|C:\\用户]{红}\\|文档');
// 一行一行来，行首的记号留在外面
tint('|- [ ] 甲\n\n1. 乙|', 'red', '- [ ] [|甲]{红}\n\n1. [乙|]{红}');
tint('- [ ] [|甲]{红}\n1. [乙|]{红}', 'red', '- [ ] |甲\n1. 乙|');
tint('- [ ] [|甲]{红}\n1. 乙|', 'red', '- [ ] [|甲]{红}\n1. [乙|]{红}');
tint('- |x|', 'red', '- [|x|]{红}');
check('染了的 x 不是方框', M.blocks(['- [x]{红}'])[0].it.box || '', '');
tint('## |标题|', 'green', '## [|标题|]{绿}');
check('表格一格一格地染', M.tint({ text: '| 甲 | 乙 |\n| --- | --- |\n| 丙 | 丁 |', start: 0, end: 35 }, 'red').text, '| [甲]{红} | [乙]{红} |\n| --- | --- |\n| [丙]{红} | [丁]{红} |');
tint('```\n|let a|\n```', 'red', null);
tint('```\nlet| a\n```', 'red', null);
tint('|---|', 'red', null);
check('页名褪掉颜色', M.clean('# [周会]{红}纪要'), '周会纪要');
check('褪颜色留别的', M.bleach('[**周会**]{红}纪要\n```\n[字]{红}\n```'), '**周会**纪要\n```\n[字]{红}\n```');
check('导出', M.toHtml('- [周[**会**]{蓝}]{红}'), '- <font color="red">周<font color="blue">**会**</font></font>');
check('贴回来', M.fromHtml('- <font color="red">周会</font>和<font color=blue>别的</font>'), '- [周会]{红}和[别的]{蓝}');
check('不是颜色的不动', M.fromHtml('<font size="3">周会</font> <font color="red">没关上'), '<font size="3">周会</font> <font color="red">没关上');

// 乱选乱点一万次：字一个不少，选中的还是那几个字，点两下回到没颜色
{
  let seed = 7;
  const rand = (n) => (seed = (seed * 48271) % 2147483647) % n;
  const bits = ['水', '树', ' ', '**', '*', '~~', '==', '`', '[', ']', '\\', '{红}', '(u)', 'https://a.co', '1', '_'];
  const names = ['red', 'green', 'blue'];
  let bad = '';
  for (let n = 0; n < 10000 && !bad; n += 1) {
    let text = Array.from({ length: 2 + rand(12) }, () => bits[rand(bits.length)]).join('');
    const plain = M.bleach(text);
    for (let k = 0; k < 3 && !bad; k += 1) {
      const a = rand(text.length + 1);
      const z = a + rand(text.length + 1 - a);
      const next = a === z ? null : M.tint({ text, start: a, end: z }, names[rand(3)]);
      if (!next) continue;
      if (M.bleach(next.text) !== plain) bad = `${text} [${a},${z}) → ${next.text}`;
      text = next.text;
    }
  }
  check('乱点一万次，字不变', bad, '');
}

log(`${passed} 通过，${failed} 失败`);
if (failed) {
  throw new Error('notemark 测试未通过');
}
