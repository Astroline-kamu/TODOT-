/**
 * 快捷键：有哪几个、默认按什么、按下的是不是它、和谁撞了。
 * 组合写成 "Ctrl+Shift+Space"，顺序固定为 Ctrl、Alt、Shift、Super、主键。
 * 窗口里的用 "Mod"：Windows 上是 Ctrl，Mac 上 Ctrl 和 Cmd 都认。
 */
(function (root) {
  'use strict';

  /** global 的在任何软件里都能按，由 src/hotkey.rs 去注册，名字和默认值要和那边一致 */
  const ACTIONS = [
    { id: 'summon', title: '唤出 / 收起 TODOT', short: '唤出 TODOT', global: true, preset: 'Ctrl+Shift+Space' },
    { id: 'quickAdd', title: '快速输入', short: '快速输入', global: true, preset: 'Ctrl+Space' },
    { id: 'search', title: '搜索', short: '搜索', preset: 'Mod+F' },
    { id: 'newNote', title: '记事开新的一页', short: '记事开新的一页', preset: 'Mod+N' },
    { id: 'noteToTodo', title: '记事里的字转成待办', short: '转成待办', preset: 'Mod+Shift+Enter' }
  ];
  const byId = (id) => ACTIONS.find((a) => a.id === id);

  const MODS = ['Mod', 'Ctrl', 'Alt', 'Shift', 'Super'];
  const NAMED = new Set([
    'Space', 'Tab', 'Enter', 'Backquote', 'Minus', 'Equal', 'BracketLeft', 'BracketRight', 'Backslash',
    'Semicolon', 'Quote', 'Comma', 'Period', 'Slash', 'Insert', 'Delete', 'Home', 'End', 'PageUp', 'PageDown'
  ]);
  const FACE = {
    Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\',
    Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/', Up: '↑', Down: '↓', Left: '←', Right: '→'
  };
  /** Mac 的系统注册不了这几个键 */
  const NOT_ON_MAC = new Set(['Insert', 'Delete', 'Home', 'End', 'PageUp', 'PageDown']);

  function mainKey(code) {
    if (!code) return '';
    if (/^Key[A-Z]$/.test(code)) return code.slice(3);
    if (/^Digit[0-9]$/.test(code)) return code.slice(5);
    if (/^F([1-9]|1[0-2])$/.test(code)) return code;
    if (/^Arrow(Up|Down|Left|Right)$/.test(code)) return code.slice(5);
    if (code === 'NumpadEnter') return 'Enter';
    return NAMED.has(code) ? code : '';
  }

  const split = (combo) => {
    const parts = combo.split('+');
    return { key: parts[parts.length - 1], mods: new Set(parts.slice(0, -1)) };
  };

  /** 按下的是什么组合；只按着修饰键、或按了用不了的键，返回空串 */
  function fromEvent(e, mac, global) {
    const key = mainKey(e.code);
    if (!key) return '';
    const mods = [];
    if (global) {
      if (e.ctrlKey) mods.push('Ctrl');
    } else if (e.ctrlKey || (mac && e.metaKey)) {
      mods.push('Mod');
    }
    if (e.altKey) mods.push('Alt');
    if (e.shiftKey) mods.push('Shift');
    if (e.metaKey && (global || !mac)) mods.push('Super');
    return [...mods, key].join('+');
  }

  const matches = (e, combo, mac) => Boolean(combo) && fromEvent(e, mac, false) === combo;

  /** 给人看的写法 */
  function label(combo, mac) {
    if (!combo) return '';
    return combo
      .split('+')
      .map((part) => {
        if (part === 'Mod') return mac ? 'Cmd' : 'Ctrl';
        if (part === 'Alt') return mac ? 'Option' : 'Alt';
        if (part === 'Super') return mac ? 'Cmd' : 'Win';
        return FACE[part] || part;
      })
      .join('+');
  }

  /** 眼下各按什么；停用的是空串 */
  function current(settings = {}) {
    const own = settings.windowKeys || {};
    const out = {
      summon: settings.summonEnabled === false ? '' : settings.summonHotkey || byId('summon').preset,
      quickAdd: settings.hotkeyEnabled === false ? '' : settings.quickAddHotkey || byId('quickAdd').preset
    };
    for (const a of ACTIONS) {
      if (!a.global) out[a.id] = typeof own[a.id] === 'string' ? own[a.id] : a.preset;
    }
    return out;
  }

  /** 窗口里已经有固定用处的键 */
  const FIXED = {
    'Mod+C': '复制', 'Mod+V': '粘贴', 'Mod+X': '剪切', 'Mod+A': '全选', 'Mod+Z': '撤销', 'Mod+Shift+Z': '重做', 'Mod+Y': '重做',
    'Mod+B': '粗体', 'Mod+I': '斜体', 'Mod+E': '行内代码', 'Mod+K': '链接', 'Mod+Shift+X': '划掉', 'Mod+Shift+H': '标亮',
    'Mod+Shift+7': '编号列表', 'Mod+Shift+8': '圆点列表', 'Mod+Shift+9': '待办框', 'Mod+Enter': '打勾',
    'Mod+Tab': '记事翻页', 'Mod+Shift+Tab': '记事翻页', F2: '记事改名'
  };
  for (let i = 1; i <= 9; i++) FIXED[`Mod+${i}`] = '记事翻页';

  /** 哪个软件里都在用的，全局占了谁都用不成 */
  const EVERYWHERE = { C: '复制', V: '粘贴', X: '剪切', A: '全选', Z: '撤销', S: '保存' };

  /** 同一个组合换成不带 Mod 的写法，好拿全局的和窗口里的比 */
  function strict(combo, mac) {
    const { key, mods } = split(combo);
    const with_ = (mod) => MODS.filter((m) => m !== 'Mod' && (m === mod || mods.has(m))).concat(key).join('+');
    if (!mods.has('Mod')) return [with_('')];
    return mac ? [with_('Ctrl'), with_('Super')] : [with_('Ctrl')];
  }

  /** 这个组合能不能给它用；能用返回空串，不能用返回原因 */
  function problem(id, combo, keys, mac) {
    const action = byId(id);
    const { key, mods } = split(combo);
    const name = label(combo, mac);
    const fn = /^F\d+$/.test(key);
    if (!fn && !['Mod', 'Ctrl', 'Alt', 'Super'].some((m) => mods.has(m))) {
      return `单按 ${name} 会挡着打字，加上 Ctrl 或 ${mac ? 'Cmd' : 'Alt'} 再试`;
    }
    if (action.global) {
      if (mac && NOT_ON_MAC.has(key)) return `Mac 上用不了 ${name}，换一个`;
      const home = mac ? 'Super' : 'Ctrl';
      if (mods.size === 1 && mods.has(home) && EVERYWHERE[key]) return `${name} 是${EVERYWHERE[key]}，占了别的软件就用不成了`;
    } else {
      if (mods.has('Super')) return '窗口里的快捷键用不了 Win 键，换一个';
      if (/^(Up|Down|Left|Right|Home|End|PageUp|PageDown|Delete)$/.test(key)) return `${name} 是移光标、改字用的，换一个`;
      if (FIXED[combo]) return `${name} 已经是${FIXED[combo]}了，换一个`;
    }
    if (!mac && mods.size === 1 && mods.has('Alt') && /^(Tab|F4|Space)$/.test(key)) return `${name} 是 Windows 自己的，换一个`;
    if (mac && mods.size === 1 && (mods.has('Super') || mods.has('Mod')) && /^(Tab|Space|Q|W|H|M)$/.test(key)) return `${name} 是 macOS 自己的，换一个`;
    const mine = strict(combo, mac);
    const other = ACTIONS.find((a) => a.id !== id && keys[a.id] && strict(keys[a.id], mac).some((c) => mine.includes(c)));
    return other ? `${name} 已经给「${other.short}」了，换一个` : '';
  }

  const api = { ACTIONS, byId, fromEvent, matches, label, current, problem };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.TodotKeys = api;
})(typeof window !== 'undefined' ? window : globalThis);
