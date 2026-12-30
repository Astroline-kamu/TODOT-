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

// ---- 没打记号的小标题：写成认出来的那几行 ----
function titled(text, ...want) {
  const lines = text.split('\n');
  check(`titles ${JSON.stringify(text)}`, M.titles(lines, M.blocks(lines)).map((i) => lines[i]), want);
}
titled('2026 年度总结\n\n今年主要在收拾屋顶。\n\n主要成果\n1. 架子\n\n不足\n1. 太慢', '2026 年度总结', '主要成果', '不足');
titled('待补充\n【用了多少水】', '待补充');
titled('计划\n\n第一步\n先量屋顶，再买木头。', '计划', '第一步');
// 底下只有一两个字，还看不出是正文
titled('asdf\nasdf\n\n正文\na\n\ninter\n[asdf ]（阿斯蒂芬）\nxxcc');
titled('正文\na，b');
titled('正文\nasdfasdfasdfasdfasdf');
// 底下有一行成句的、一条列表或一句引用，就算
titled('正文\na\n今天把接口那块重新理了一遍，明天接着弄。', '正文');
titled('正文\n今天把接口那块重新理了一遍又接着弄', '正文');
titled('Notes\nThe pump failed twice before noon', 'Notes');
titled('买菜\n- 葱', '买菜');
titled('他说\n> 改天请你吃饭', '他说');
titled('买牛奶\n\n买鸡蛋\n\n买咖啡豆\n\n买面包');
titled('买牛奶\n\n买鸡蛋\n\n买咖啡豆\n\n回来记得把门锁上。');
titled('就这一行');
titled('正文写完了。\n接着写的短行\n再来一行。');
titled('这句话有句号。\n\n这一行就是正文，比较长，长到不会有人拿它当标题看。');
titled('总目标：\n先种活');
titled('明年要把屋顶那一整块地全都收拾出来再说\n然后呢。');
titled('- 列表\n\n# 真标题\n正文。');
titled('\u3000\u3000缩进的一行\n正文。');
titled('```\n代码里的短行\n\n还是代码。\n```');
titled('');

// ---- 值得看一眼的：写成 “类型:字” ----
const tint = (text, ...want) => check(`tints ${text}`, M.tints(text).map((t) => `${t.type}:${text.slice(t.from, t.to)}`), want);
tint('【全年用了多少水、省了多少】', 'open:【全年用了多少水、省了多少】');
tint('收件人：【】', 'label:收件人', 'open:【】');
tint('全年 6 顿（估），到年底 4 家(待确认)。', 'open:（估）', 'open:(待确认)');
tint('时间待定', 'open:待定');
tint('地点待确认，人数待补充。', 'open:待确认', 'open:待补充');
tint('TODO 换水管', 'open:TODO');
tint('等待确认');
tint('付了待定金');
tint('招待客人，接待补充人员');
tint('这个项目（老周主做）和堆肥箱（表妹主做）');
tint('架子和棚：木头、铁丝都行', 'label:架子和棚');
tint('AI 管家和客服：能查知识库', 'label:AI 管家和客服');
tint('Notes: buy milk', 'label:Notes');
tint('今年我主要做屋顶那块地：3 月搭架子');
tint('12：30 开会');
tint('10:30 开会');
tint('看这里，重点：先浇水');
tint('https://a.com');
check('tints 从哪儿数起', M.tints('（估）', 10), [{ type: 'open', from: 10, to: 13 }]);
check('tints 标题里只认带括号的', M.tints('预算：（待定）', 0, false).map((x) => x.type), ['open']);
check('tints 标题就叫待补充', M.tints('待补充', 0, false), []);

log(`${passed} 通过，${failed} 失败`);
if (failed) {
  throw new Error('notemark 测试未通过');
}
