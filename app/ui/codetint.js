/*
 * Copyright (c) 2026 Niyredra All rights reserved.
 *
 * @date: 12/30/2026, 01:58 PM
 * @author: Niyredra <Astroline_kamu@outlook.com>
 *
 * https://niyredra.com
 *
 * 在下Niyredra，全宇宙最凶狠的龙！
 * 嗷～
 *
 */

/**
 * 给记事本的代码块上色：把一段代码切成一截截，说出每截是什么，颜色在 styles.css 的 .nc-*。
 * 只求看着顺眼，不求跟编译器一样准；认不出就不上色，绝不改字。
 *
 * type：kw 关键字 / str 字符串 / num 数字和常量 / com 注释 / fn 函数名、命令 / type 类型、变量 /
 *       prop 键名、属性 / add、del 是 diff 里加的和删的行
 */
(function (root) {
  'use strict';

  const set = (s) => new Set(s.split(/\s+/).filter(Boolean));
  const END = '(?![\\s\\S])'; // 整段的末尾。没写完的字符串、注释一直算到这儿

  // ---- 一截一截怎么切：同一个位置，排在前面的先认 ----

  const SLASH = ['com', '\\/\\/[^\\n]*'];
  const STAR = ['com', `\\/\\*[\\s\\S]*?(?:\\*\\/|${END})`];
  const HASH = ['com', '#[^\\n]*'];
  const DOUBLE = ['str', '"(?:[^"\\\\\\n]|\\\\[\\s\\S])*"?'];
  const SINGLE = ['str', "'(?:[^'\\\\\\n]|\\\\[\\s\\S])*'?"];
  const TICK = ['str', '`(?:[^`\\\\]|\\\\[\\s\\S])*`?'];
  const TRIPLE = ['str', `[rbfuRBFU]{0,2}(?:"""[\\s\\S]*?(?:"""|${END})|'''[\\s\\S]*?(?:'''|${END}))`];
  const PREFIXED = ['str', `[rbfuRBFU]{1,2}(?:"(?:[^"\\\\\\n]|\\\\[\\s\\S])*"?|'(?:[^'\\\\\\n]|\\\\[\\s\\S])*'?)`];
  const REGEX = ['regex', '\\/(?![*\\/])(?:[^\\\\\\/\\[\\n]|\\\\.|\\[(?:[^\\]\\\\\\n]|\\\\.)*\\])+\\/[a-z]*'];
  const CHAR = ['str', "'(?:\\\\[^'\\n]+|[^'\\\\\\n])'"]; // Rust 的 'a 是生命周期，配上右引号才算字符
  const NUM = ['num', '(?:0[xXbBoO][\\da-fA-F_]+|\\d[\\d_]*(?:\\.\\d[\\d_]*)?(?:[eE][+-]?\\d+)?)[a-zA-Z%]*'];
  const AT = ['type', '@[A-Za-z_][\\w.]*'];
  const WORD = ['word', '[A-Za-z_$\\u4e00-\\u9fa5][\\w$\\u4e00-\\u9fa5]*'];

  const JS = 'as async await break case catch class const continue debugger default delete do else export extends finally for from function get if import in instanceof let new of return set static super switch this throw try typeof var void while with yield';
  const TS = `${JS} abstract any boolean declare enum implements interface keyof namespace never number object private protected public readonly satisfies string symbol type unknown`;
  const CONST = set('true false null undefined None True False nil NULL NaN Infinity nullptr');

  const like = (words, ...rules) => ({ words: set(words), rules });
  const LANGS = {
    js: like(JS, SLASH, STAR, DOUBLE, SINGLE, TICK, REGEX, NUM, AT, WORD),
    ts: like(TS, SLASH, STAR, DOUBLE, SINGLE, TICK, REGEX, NUM, AT, WORD),
    java: like('abstract assert boolean break byte case catch char class const continue default do double else enum extends final finally float for if implements import instanceof int interface long native new package permits private protected public record return sealed short static strictfp super switch synchronized this throw throws transient try var void volatile while yield', SLASH, STAR, ['str', `"""[\\s\\S]*?(?:"""|${END})`], DOUBLE, SINGLE, NUM, AT, WORD),
    kotlin: like('abstract as break by class companion const constructor continue data do else enum final for fun if import in init inline interface internal is lateinit object open operator out override package private protected public return sealed super suspend this throw try typealias val var when where while', SLASH, STAR, ['str', `"""[\\s\\S]*?(?:"""|${END})`], DOUBLE, SINGLE, NUM, AT, WORD),
    swift: like('actor as async await break case catch class continue default defer deinit do else enum extension fallthrough fileprivate final for func guard if import in init inout internal is let mutating open operator override private protocol public repeat rethrows return self Self static struct subscript super switch throw throws try typealias var weak where while', SLASH, STAR, ['str', `"""[\\s\\S]*?(?:"""|${END})`], DOUBLE, NUM, AT, WORD),
    c: like('alignas alignof asm auto bool break case catch char class concept const consteval constexpr constinit const_cast continue co_await co_return co_yield decltype default delete do double dynamic_cast else enum explicit export extern final float for friend goto if inline int long mutable namespace new noexcept operator override private protected public register reinterpret_cast requires return short signed sizeof static static_assert static_cast struct switch template this thread_local throw try typedef typeid typename union unsigned using virtual void volatile while', SLASH, STAR, ['kw', '#[ \\t]*[a-z]+'], DOUBLE, SINGLE, NUM, WORD),
    cs: like('abstract as async await base bool break byte case catch char checked class const continue decimal default delegate do double else enum event explicit extern finally fixed float for foreach get goto if implicit in int interface internal is lock long namespace new object operator out override params partial private protected public readonly record ref return sbyte sealed set short sizeof static string struct switch this throw try typeof uint ulong unchecked unsafe ushort using var virtual void volatile when where while yield', SLASH, STAR, ['str', '[$@]{1,2}"(?:[^"]|"")*"?'], DOUBLE, SINGLE, NUM, WORD),
    go: like('any bool break byte case chan const continue default defer else error fallthrough float32 float64 for func go goto if import int int32 int64 interface map package range return rune select string struct switch type uint uint32 uint64 var', SLASH, STAR, DOUBLE, SINGLE, TICK, NUM, WORD),
    rust: like('as async await bool break char const continue crate dyn else enum extern f32 f64 fn for i8 i16 i32 i64 i128 if impl in isize let loop match mod move mut pub ref return self static str struct super trait type u8 u16 u32 u64 u128 union unsafe use usize where while', SLASH, STAR, ['type', '#!?\\[[^\\]\\n]*\\]'], DOUBLE, CHAR, ['type', "'[a-z_]\\w*"], NUM, ['fn', '[A-Za-z_]\\w*!(?=[\\s({[])'], WORD),
    php: like('abstract and array as break case catch class clone const continue declare default do echo else elseif empty enum extends final finally fn for foreach function global if implements include include_once instanceof interface isset list match namespace new or print private protected public readonly require require_once return static switch throw trait try unset use var while yield', SLASH, STAR, HASH, ['kw', '<\\?(?:php|=)?|\\?>'], DOUBLE, SINGLE, ['type', '\\$\\w+'], NUM, WORD),
    python: like('and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return self try while with yield', HASH, TRIPLE, PREFIXED, DOUBLE, SINGLE, NUM, AT, WORD),
    ruby: like('alias and begin break case class def do else elsif end ensure for if in module next not or redo require rescue retry return self super then undef unless until when while yield', HASH, DOUBLE, SINGLE, ['type', '[:@$]{1,2}[A-Za-z_]\\w*'], NUM, WORD),
    lua: like('and break do else elseif end for function goto if in local not or repeat return then until while', ['com', `--\\[\\[[\\s\\S]*?(?:\\]\\]|${END})`], ['com', '--[^\\n]*'], DOUBLE, SINGLE, NUM, WORD),
    sql: { ...like('add all alter and any as asc auto_increment begin between bigint boolean by case char check column commit constraint create cross current_timestamp database date datetime decimal default delete desc distinct double drop else end exists explain float foreign from full group having if in index inner insert int integer into is join key left like limit not null offset on or order outer partition primary references replace returning right rollback select set table text then timestamp top transaction truncate union unique update values varchar view when where with', ['com', '--[^\\n]*'], STAR, SINGLE, DOUBLE, ['type', '`[^`\\n]*`?'], NUM, WORD), nocase: true },
    shell: { ...like('if then else elif fi for while until do done case esac in function select time return export local readonly declare unset source set shift exit break continue', ['com', '(?:^|(?<gap>[ \\t;]))#[^\\n]*'], ['str', '\\$?"(?:[^"\\\\]|\\\\[\\s\\S])*"?'], ['str', "'[^'\\n]*'?"], ['type', '\\$(?:\\{[^}\\n]*\\}?|\\w+|[?!#@*$-])'], ['prop', '--?[A-Za-z][\\w-]*'], ['sh', '[\\w.\\/~+@%:,-]+']), sh: true },
    powershell: { ...like('begin break catch class continue data do dynamicparam else elseif end enum exit filter finally for foreach from function hidden if in param process return static switch throw trap try until using while', ['com', `<#[\\s\\S]*?(?:#>|${END})`], HASH, ['str', '"(?:[^"`]|`[\\s\\S])*"?'], ['str', "'[^'\\n]*'?"], ['type', '\\$(?:\\{[^}\\n]*\\}?|[\\w:]+|[?_^$])'], ['type', '\\[[A-Za-z][\\w.]*(?:\\[\\])?\\]'], ['fn', '[A-Za-z]+-[A-Za-z]\\w*'], ['prop', '-[A-Za-z]+'], NUM, WORD), nocase: true },
    json: like('', SLASH, STAR, ['key', '"(?:[^"\\\\\\n]|\\\\.)*"(?=\\s*:)'], DOUBLE, ['num', '-?\\d+(?:\\.\\d+)?(?:[eE][+-]?\\d+)?'], WORD),
    yaml: like('', ['com', '(?:^|(?<gap>[ \\t]))#[^\\n]*'], ['kw', '^---$|^\\.\\.\\.$'], ['yaml', '"[^"\\n]*"?|\'[^\'\\n]*\'?|[\\w.$\\/\\u4e00-\\u9fa5-]+'], ['type', '[&*!][\\w!\\/-]+']),
    ini: like('', ['com', '^[ \\t]*[#;][^\\n]*'], ['com', '(?<gap>[ \\t])#[^\\n]*'], ['type', '^[ \\t]*\\[[^\\n]*\\][ \\t]*$'], ['key', '^[ \\t]*[\\w.\\-\\u4e00-\\u9fa5]+(?=[ \\t]*[=:])'], TRIPLE, DOUBLE, SINGLE, NUM, WORD),
    docker: like('FROM RUN CMD LABEL EXPOSE ENV ADD COPY ENTRYPOINT VOLUME USER WORKDIR ARG ONBUILD STOPSIGNAL HEALTHCHECK SHELL AS', ['com', '^[ \\t]*#[^\\n]*'], DOUBLE, SINGLE, ['type', '\\$(?:\\{[^}\\n]*\\}?|\\w+)'], ['prop', '--[a-z][\\w-]*'], NUM, WORD),
    css: like('', STAR, ['com', '(?:^|(?<gap>[\\s;{}]))\\/\\/[^\\n]*'], DOUBLE, SINGLE, ['kw', '@[\\w-]+|!important'], ['type', '--[\\w-]+|\\$[\\w-]+'], ['num', '#[\\da-fA-F]{3,8}(?![\\w-])(?=[^{}\\n]{0,200}(?:[;}\\n]|(?![\\s\\S])))'], ['type', '[.#][A-Za-z_][\\w-]*'], ['num', '-?(?:\\d+(?:\\.\\d+)?|\\.\\d+)(?:%|[a-z]+)?'], ['css', '[a-zA-Z-]+']),
    html: like('', ['com', `<!--[\\s\\S]*?(?:-->|${END})`], ['com', '<![A-Za-z][^>\\n]*>?|<\\?[^>\\n]*>?'], ['kw', '<\\/?[A-Za-z][\\w:.-]*|\\/?>'], ['html', '[\\w:@.#*-]+'], ['attr', '"[^"]*"?|\'[^\']*\'?'], ['num', '&#?\\w+;']),
    diff: like('', ['com', '^(?:diff |index |--- |\\+\\+\\+ |Index: )[^\\n]*'], ['type', '^@@[^\\n]*'], ['add', '^\\+[^\\n]*'], ['del', '^-[^\\n]*'])
  };

  const ALIAS = {
    javascript: 'js', jsx: 'js', mjs: 'js', cjs: 'js', node: 'js', typescript: 'ts', tsx: 'ts',
    kt: 'kotlin', groovy: 'java', scala: 'kotlin', dart: 'java',
    'c++': 'c', cpp: 'c', cc: 'c', h: 'c', hpp: 'c', objc: 'c', 'c#': 'cs', csharp: 'cs', golang: 'go', rs: 'rust',
    py: 'python', python3: 'python', rb: 'ruby',
    mysql: 'sql', postgresql: 'sql', postgres: 'sql', pgsql: 'sql', sqlite: 'sql', plsql: 'sql',
    sh: 'shell', bash: 'shell', zsh: 'shell', console: 'shell', terminal: 'shell', bat: 'shell', cmd: 'shell', ps1: 'powershell', ps: 'powershell', pwsh: 'powershell',
    jsonc: 'json', json5: 'json', yml: 'yaml', toml: 'ini', properties: 'ini', env: 'ini', conf: 'ini', dockerfile: 'docker',
    scss: 'css', less: 'css', xml: 'html', svg: 'html', vue: 'html', htm: 'html', xhtml: 'html', svelte: 'html', patch: 'diff'
  };
  const PLAIN = set('text txt plain plaintext log output md markdown mermaid none');

  const MAX_TEXT = 120000; // 再长就不上色了，免得打一个字等半天
  const MAX_ROW = 600;     // 一行里最多这么多截，压成一行的 JSON 只染前头

  /**
   * 没写语言时照样子猜，猜不准就返回空串，按白字放着。
   *
   * 有一船货没贴单子。伙计掀开草帘看两眼：花括号成对、句句分号收尾的，像是那家的；
   * 看着谁家的都像，就原样堆在墙根，不乱贴。
   */
  function guess(text) {
    const s = text.slice(0, 4000).trim();
    if (!s) return '';
    const hits = (re) => (s.match(re) || []).length;
    if (/^(?:diff --git |--- [^\n]+\n\+\+\+ |@@ -\d)/m.test(s)) return 'diff';
    if (/^[[{]/.test(s) && /[\]}]$/.test(s) && /^[[{]\s*(?:"|[\]}]|[[{]|-?\d)/.test(s) && (/"\s*:/.test(s) || /^\[/.test(s)) && !/;\s*$/m.test(s)) return 'json';
    if (/^#!.*\b(?:ba|z|)sh\b/.test(s)) return 'shell';
    if (/^#!.*\bpython/.test(s)) return 'python';
    if (/^(?:<!DOCTYPE|<\?xml|<!--|<[A-Za-z][\w:-]*(?:\s[^<>]*)?\/?>)/i.test(s)) return 'html';
    if (/^\s*(?:select\b[\s\S]+\bfrom\b|insert\s+into\b|update\s+\S+\s+set\b|delete\s+from\b|(?:create|alter|drop)\s+(?:table|index|view|database)\b)/i.test(s)) return 'sql';
    if (/^FROM \S+/.test(s) && /^(?:RUN|CMD|COPY|WORKDIR|ENTRYPOINT) /m.test(s)) return 'docker';
    if (/\bfn \w+[^\n]*\{|\blet mut \b|\bimpl\b[^\n]*\{|\bprintln!\(/.test(s)) return 'rust';
    if (/^package \w+\s*$/m.test(s) || /\bfunc (?:\([^)]*\) )?\w+\(/.test(s)) return 'go';
    if (/^\s*#\s*include\s*[<"]/m.test(s)) return 'c';
    if (/\b(?:public|private|protected) (?:static |final |abstract )*[\w<>[\], ]+ \w+\s*[({=;]|^import (?:java|org|com)\./m.test(s)) return 'java';
    if (/^\s*(?:async )?(?:def \w+\([^\n]*|class \w+(?:\([^)\n]*\))?|for [\w, ]+ in [^\n]+|try|except\b[^\n]*):\s*(?:#[^\n]*)?$/m.test(s) || /^(?:from [\w.]+ import |import \w+(?:, \w+)*\s*$)/m.test(s)) return 'python';
    if (/\b(?:const|let|var) [\w${[]|=>|\bfunction\b[^\n]*\(|\bconsole\.\w+\(|^(?:import|export) /m.test(s)) return /^\s*(?:interface|type|enum) \w+|[\w)\]]\??: (?:string|number|boolean|any|void)\b/m.test(s) ? 'ts' : 'js';
    if (/^[.#@:\w][^{};\n]*\{[^{}]*[\w-]+\s*:[^{}]*\}/m.test(s) && !/\)\s*\{/.test(s)) return 'css';
    const rows = s.split('\n').filter((l) => l.trim());
    if (hits(/^(?:\$ |(?:sudo|cd|ls|git|npm|npx|pnpm|yarn|pip3?|brew|apt|docker|kubectl|curl|cargo|mkdir|rm|cp|mv|echo|export|ssh|chmod|cat|grep) )/gm) * 2 >= rows.length) return 'shell';
    if (rows.length > 1 && rows.every((l) => /^\s*(?:#|- |[\w.$-]+:(?:\s|$))/.test(l))) return 'yaml';
    return '';
  }

  /** 围栏上写的名字，换成认得的语言；写了 text、log 这类就是不要颜色 */
  function langOf(name, text) {
    const key = (name || '').trim().toLowerCase().split(/[\s{,:]/)[0].replace(/^\./, '');
    if (PLAIN.has(key)) return '';
    const lang = ALIAS[key] || key;
    return Object.prototype.hasOwnProperty.call(LANGS, lang) ? lang : guess(text);
  }

  const compiled = {};
  function reader(lang) {
    if (!compiled[lang]) {
      // gap 是注释前面那个空格，只用来认，不上色；同名的组不能重复，编上号
      let n = 0;
      const src = LANGS[lang].rules.map(([, re], i) => `(?<r${i}>${re.replace(/\(\?<gap>/g, () => `(?<gap${(n += 1)}>`)})`).join('|');
      compiled[lang] = { re: new RegExp(src, 'gm'), types: LANGS[lang].rules.map(([t]) => t), gaps: n };
    }
    return compiled[lang];
  }

  /**
   * 切一整段，返回 [type, from, to]，按先后排好。
   *
   * 夜里到的货，栈房先把封了口的箱子整箱搬到一边，箱面上写着什么，是箱子里的事，不拆。
   * 剩下散着的，才一件件照名册点名。
   */
  function scan(text, lang) {
    const { words, nocase, sh } = LANGS[lang];
    const { re, types, gaps } = reader(lang);
    const out = [];
    let last = ''; // 上一个有意义的字符，用来分除号和正则、认命令的开头
    let end = 0;
    let assign = false; // shell 里刚写了 A=，等值过去，后面还是命令的开头
    const after = (from, want) => want.test(text.slice(from, from + 200));
    re.lastIndex = 0;
    for (let m = re.exec(text); m; m = re.exec(text)) {
      if (!m[0]) {
        re.lastIndex += 1;
        continue;
      }
      let type = types.find((_, i) => m.groups[`r${i}`] !== undefined);
      const w = m[0];
      let from = m.index;
      const to = from + w.length;
      const between = text.slice(end, from);
      if (between.trim()) last = between.trim().slice(-1);
      if (sh && /(?:^|\n)[ \t]*[$>%] $/.test(between)) last = ';'; // 从终端抄来的提示符
      const fresh = !last || between.includes('\n') || /[|;&(`{]/.test(last);

      if (type === 'regex') {
        if (/[\w$)\]]/.test(last)) { // 前面是个值，那这是除号
          re.lastIndex = from + 1;
          last = '/';
          end = from + 1;
          continue;
        }
        type = 'str';
      } else if (type === 'attr') {
        type = last === '=' ? 'str' : ''; // 正文里的引号不是属性值
      } else if (type === 'key') type = 'prop';
      else if (type === 'yaml') {
        if (after(to, /^[ \t]*:(?:\s|$)/) && !/[^\s:]/.test(text.slice(text.lastIndexOf('\n', from - 1) + 1, from).replace(/^[\s-]+/, ''))) type = 'prop';
        else type = /^["']/.test(w) ? 'str' : /^-?\d[\d.]*$/.test(w) || /^(?:true|false|null|yes|no|on|off)$/i.test(w) ? 'num' : '';
      } else if (type === 'css') type = text[to] === '(' ? 'fn' : after(to, /^[ \t]*:[^{}\n]*(?:[;}\n]|$)/) ? 'prop' : '';
      else if (type === 'html') type = after(to, /^\s*=\s*["'{]/) ? 'prop' : '';
      else if (type === 'com') {
        for (let g = 1; g <= gaps; g += 1) if (m.groups[`gap${g}`] !== undefined) from += 1;
      } else if (type === 'sh' || type === 'word') {
        const known = words.has(nocase ? w.toLowerCase() : w);
        const next = /^[ \t]*(.)/.exec(text.slice(to, to + 12));
        const member = last === '.' && from === end + between.length && between.endsWith('.');
        if (sh) type = known && fresh ? 'kw' : /^\d+(?:\.\d+)*$/.test(w) ? 'num' : text[to] === '=' ? 'type' : fresh ? 'fn' : '';
        else if (known && !member) type = 'kw';
        else if (CONST.has(w)) type = 'num';
        else if (next && next[1] === '(') type = 'fn';
        else if (/^[A-Z][A-Z\d_]+$/.test(w)) type = 'num';
        else if (/^[A-Z]\w*[a-z]\w*$/.test(w) && lang !== 'yaml' && lang !== 'ini' && lang !== 'docker') type = 'type';
        else type = '';
      }
      if (type) out.push([type, from, to]);
      if (type !== 'com') {
        // sudo、then、A=1 后头，还是命令的开头
        const lead = sh && ((fresh && (type === 'kw' || w === 'sudo')) || (assign && last === '='));
        assign = sh && fresh && text[to] === '=';
        last = lead ? ';' : w.slice(-1);
      }
      end = to;
    }
    return out;
  }

  /** 网页里夹着的脚本和样式，各按各的认 */
  function scanPage(text) {
    const out = [];
    let at = 0;
    const put = (part, lang, base) => {
      for (const [t, a, b] of scan(part, lang)) out.push([t, a + base, b + base]);
    };
    for (const m of text.matchAll(/(<(script|style)\b[^>]*>)([\s\S]*?)(?=<\/\2|$(?![\s\S]))/gi)) {
      const from = m.index + m[1].length;
      put(text.slice(at, from), 'html', at);
      put(m[3], m[2].toLowerCase() === 'style' ? 'css' : /\blang\s*=\s*["']ts/.test(m[1]) ? 'ts' : 'js', from);
      at = from + m[3].length;
    }
    put(text.slice(at), 'html', at);
    return out;
  }

  /** 一段代码（每行一个字符串）→ 每行一组 { type, from, to }，from、to 是在那一行里的位置 */
  function paint(rows, name = '') {
    const out = rows.map(() => []);
    const text = rows.join('\n');
    if (text.length > MAX_TEXT) return out;
    const lang = langOf(name, text);
    if (!lang) return out;
    let row = 0;
    let start = 0;
    for (const [type, from, to] of lang === 'html' ? scanPage(text) : scan(text, lang)) {
      while (from > start + rows[row].length) {
        start += rows[row].length + 1;
        row += 1;
      }
      // 跨行的（块注释、多行字符串）按行切开
      for (let r = row, s = start; r < rows.length && s < to; s += rows[r].length + 1, r += 1) {
        const [a, b] = [Math.max(from, s) - s, Math.min(to, s + rows[r].length) - s];
        if (b > a && out[r].length < MAX_ROW) out[r].push({ type, from: a, to: b });
      }
    }
    return out;
  }

  const api = { paint, guess, langOf };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotCodeTint = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
