/**
 * 输入识别测试，在 app/ 目录下运行：
 *   node ui-tests/quickparse.test.js
 * macOS 没装 node 时可用系统自带的 JavaScriptCore：
 *   /System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc ui-tests/quickparse.test.js
 */
/* global load, print */
const inNode = typeof require === 'function' && typeof process !== 'undefined';
if (!inNode) load('ui/quickparse.js');
const { QuickParseSession } = inNode ? require('../ui/quickparse.js') : globalThis.TodotQuickParse;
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

// 2026-12-27 是星期日
const SUNDAY_NOON = [2026, 11, 27, 12, 20];
function session(text, now = SUNDAY_NOON) {
  const s = new QuickParseSession({ now: () => new Date(...now) });
  s.setText(text);
  return s;
}
const DEFAULT = '2026-12-27T17:30';

/** 每行：输入 → 标题、截止、重复、重点 */
function expectParse(text, title, dueAt, recurrence = '', important = false, now = SUNDAY_NOON) {
  const s = session(text, now);
  check(text, [s.title, s.dueAt, s.recurrence, s.important], [title, dueAt, recurrence, important]);
}
/** 什么都不该认出来 */
function expectPlain(text) {
  const s = session(text);
  check(`不该识别：${text}`, [s.title, s.chips.map((c) => c.label), s.dueAt], [text, [], DEFAULT]);
}

// ---- 日期与时刻
expectParse('明天下午四点 交报告 !', '交报告', '2026-12-28T16:00', '', true);
expectParse('明天下午四点交报告', '交报告', '2026-12-28T16:00');
expectParse('交报告 明天', '交报告', '2026-12-28T17:30');
expectParse('交报告，明天下午四点前', '交报告', '2026-12-28T16:00');
expectParse('在明天下午四点之前交报告', '交报告', '2026-12-28T16:00');
expectParse('最晚后天中午 回邮件', '回邮件', '2026-12-29T12:00');
expectParse('大后天上午十点半 面试', '面试', '2026-12-30T10:30');
expectParse('跟老王明天下午三点吃饭', '跟老王吃饭', '2026-12-28T15:00');
expectParse('明天下午四点的面试', '面试', '2026-12-28T16:00');
expectParse('整理明天的会议材料', '整理会议材料', '2026-12-28T17:30');
expectParse('今晚8点 倒垃圾', '倒垃圾', '2026-12-27T20:00');
expectParse('今晚倒垃圾', '倒垃圾', '2026-12-27T21:00');
expectParse('明早 赶高铁', '赶高铁', '2026-12-28T09:30');
expectParse('今晚12点 抢票', '抢票', '2026-12-27T23:59');
expectParse('明天凌晨两点 看球', '看球', '2026-12-28T02:00');
expectParse('明天晚上一点 看球', '看球', '2026-12-29T01:00');
expectParse('明天 16:30 评审', '评审', '2026-12-28T16:30');
expectParse('明天１６：３０评审', '评审', '2026-12-28T16:30');
expectParse('明天四点二十五分开会', '开会', '2026-12-28T16:25');
expectParse('明天9点一刻开会', '开会', '2026-12-28T09:15');
expectParse('明天4点10个人开会', '10个人开会', '2026-12-28T16:00');
expectParse('email Bob 明天 re budget', 'email Bob re budget', '2026-12-28T17:30');

// ---- 没说哪天：取下一个还没过去的时刻
expectParse('四点 开会', '开会', '2026-12-27T16:00');
expectParse('三点开会', '开会', '2026-12-27T15:00');
expectParse('九点 看直播', '看直播', '2026-12-27T21:00');
expectParse('上午九点 站会', '站会', '2026-12-28T09:00');
expectParse('9:30 站会', '站会', '2026-12-28T09:30');
expectParse('半夜两点 看球', '看球', '2026-12-28T02:00', '', false, [2026, 11, 27, 23, 0]);
expectParse('明天九点 站会', '站会', '2026-12-28T09:00');
expectParse('今天九点 站会', '站会', '2026-12-27T21:00');

// ---- 星期与具体日期
expectParse('周一 交周报', '交周报', '2026-12-28T17:30');
expectParse('周日 大扫除', '大扫除', '2026-12-27T17:30');
expectParse('下周一 交周报', '交周报', '2026-12-28T17:30');
expectParse('下周五下午三点评审', '评审', '2027-01-01T15:00');
expectParse('下下周三 体检', '体检', '2027-01-06T17:30');
expectParse('周三三点开会', '开会', '2026-12-30T15:00');
expectParse('周三十点开会', '开会', '2026-12-30T10:00');
expectParse('12月31日 对账', '对账', '2026-12-31T17:30');
expectParse('十二月三十一号对账', '对账', '2026-12-31T17:30');
expectParse('1月5号 续费', '续费', '2027-01-05T17:30');
expectParse('30号 还信用卡', '还信用卡', '2026-12-30T17:30');
expectParse('5号 还信用卡', '还信用卡', '2027-01-05T17:30');
expectParse('2027-01-15 续域名', '续域名', '2027-01-15T17:30');
expectParse('2月30日 不存在', '2月30日 不存在', DEFAULT);

// ---- 相对时间
expectParse('30分钟后 关火', '关火', '2026-12-27T12:50');
expectParse('半小时后关火', '关火', '2026-12-27T12:50');
expectParse('一个半小时后 收衣服', '收衣服', '2026-12-27T13:50');
expectParse('2小时后收衣服', '收衣服', '2026-12-27T14:20');
expectParse('1.5小时后收衣服', '收衣服', '2026-12-27T13:50');
expectParse('三天后下午四点 复查', '复查', '2026-12-30T16:00');
expectParse('两周后 复查', '复查', '2027-01-10T17:30');

expectParse('3天内完成初稿', '完成初稿', '2026-12-30T17:30');
expectParse('10天后交报告', '交报告', '2027-01-06T17:30');
expectParse('交报告 十五天之后', '交报告', '2027-01-11T17:30');
expectParse('一百天后 复盘', '复盘', '2027-04-06T17:30');
expectParse('3日后交报告', '交报告', '2026-12-30T17:30');
expectParse('三日内交报告', '交报告', '2026-12-30T17:30');
expectParse('过3天交报告', '交报告', '2026-12-30T17:30');
expectParse('再过两天下午四点 交报告', '交报告', '2026-12-29T16:00');
expectParse('过3天后交报告', '交报告', '2026-12-30T17:30');
expectParse('24小时内 回复', '回复', '2026-12-28T12:20');
expectParse('过30分钟后叫我', '叫我', '2026-12-27T12:50');
expectParse('明年1月1日 看日出', '看日出', '2027-01-01T17:30');
expectParse('这周五交稿', '交稿', '2027-01-01T17:30', '', false, [2026, 11, 29, 9, 0]);

// ---- 重复
expectParse('每天早上九点 站会', '站会', '2026-12-28T09:00', 'daily');
expectParse('每天九点 站会', '站会', '2026-12-28T09:00', 'daily');
expectParse('每天 背单词', '背单词', '2026-12-27T17:30', 'daily');
expectParse('每晚十点吃药', '吃药', '2026-12-27T22:00', 'daily');
expectParse('每天晚上 背单词', '背单词', '2026-12-27T21:00', 'daily');
expectParse('每个工作日 9:30 打卡', '打卡', '2026-12-28T09:30', 'weekdays');
expectParse('每工作日18:00写日报', '写日报', '2026-12-28T18:00', 'weekdays');
expectParse('每周一上午十点 例会', '例会', '2026-12-28T10:00', 'weekly');
expectParse('每周三三点开会', '开会', '2026-12-30T15:00', 'weekly');
expectParse('每周日 9:00 跑步', '跑步', '2027-01-03T09:00', 'weekly');
expectParse('每周一次 复盘', '复盘', '2026-12-27T17:30', 'weekly');
expectParse('每周会议', '会议', '2026-12-27T17:30', 'weekly');

// ---- 重点
expectParse('! 交报告', '交报告', DEFAULT, '', true);
expectParse('！交报告', '交报告', DEFAULT, '', true);
expectParse('交报告！！', '交报告', DEFAULT, '', true);
expectParse('交报告 ！明天', '交报告', '2026-12-28T17:30', '', true);

// ---- 宁可不认
[
  '买《明天》那本书',
  '听“明天会更好”',
  '太好了！',
  '整理三点建议',
  '提三点意见给老板',
  '买一点水果',
  '这个设计有一点别扭',
  '以下三点需要确认',
  '第三点再改改',
  '写工作日志',
  '写周日志',
  '说明天气情况',
  '说明晚点发',
  '以后天天跑步',
  '一周一次复盘',
  '改 3号会议室 门牌',
  '坐5号线',
  '修昨天下午三点的故障',
  '补上周五的会议纪要',
  '周一到周五 值班',
  '9点到11点 开会',
  '14:00-15:00 面试',
  '每月5号上午十点 交房租',
  '每周一三五 健身',
  '每周末 大扫除',
  '每两周 复盘',
  '每隔一天 浇水',
  '升级到 1.2.3',
  '比例调成 16:9',
  '看 https://a.com/2026-12-31/9:30',
  '删 2026-12-31.log',
  '3.5点评分',
  '讨论前端排期',
  '去掉 !important 样式',
  '判断 a != b',
  '今日头条投稿',
  '最晚一班车几点',
  '这周五下午三点交稿',
  '28号-30号 出差',
  '12月28日到30日 出差',
  '周二至周四 培训',
  '三周后的周五 聚会',
  '导出最近三天内的日志',
  '3天内容排期',
  '五六天后交报告',
  '两三天后下午四点 复查',
  '几十天后复查',
  '一百二十天后复盘',
  '五六个小时后收衣服',
  '3到5天后交报告',
  '3-5天后交报告',
  '3天到5天后交报告',
  '第三天后复查',
  '15日后开放预约',
  '过两天再说',
  '过一天算一天',
  '过三天假期',
  '超过3天未付的订单',
  '不过3天就坏了',
  '今年3月1日的账单'
].forEach(expectPlain);
expectParse('明天前端联调', '前端联调', '2026-12-28T17:30');
expectParse('明天下午茶', '下午茶', '2026-12-28T17:30');
expectParse('明天9点到11点开会', '9点到11点开会', '2026-12-28T17:30');

// ---- 只有时间没有事：标题保留原文
expectParse('明天下午四点', '明天下午四点', '2026-12-28T16:00');

// ---- 只识别首行，明细原样
{
  const s = session('明天 交报告\n后天下午三点再核对一遍 !');
  check('首行与明细', [s.title, s.notes, s.dueAt, s.important], ['交报告', '后天下午三点再核对一遍 !', '2026-12-28T17:30', false]);
}

// ---- 标签
{
  const s = session('明天下午四点 交报告 !');
  check('标签文字', s.chips.map((c) => c.label), ['明天 · 周一', '16:00', '重点']);
  check('只有时刻时带上哪天', session('上午九点 站会').chips.map((c) => c.label), ['明天 09:00']);
  check('每周标签写明周几', session('每周三三点开会').chips.map((c) => c.label), ['15:00', '↻ 每周三']);
}

// ---- 叉掉
{
  const s = session('明天会更好 歌单 周五交');
  s.reject(s.chips[0].key);
  check('叉掉后还回标题，并让位给后面的词', [s.title, s.dueAt], ['明天会更好 歌单 交', '2027-01-01T17:30']);
  s.setText('明天会更好 歌单 周五交了');
  check('接着打字仍记得叉掉过', s.title, '明天会更好 歌单 交了');
  s.setText('歌单');
  s.setText('歌单 明天');
  check('删掉重打照常识别', [s.title, s.dueAt], ['歌单', '2026-12-28T17:30']);
}
{
  const s = session('明天会更好 歌单 今晚八点');
  check('第二个日期整段留着', [s.title, s.chips.length], ['会更好 歌单 今晚八点', 1]);
  s.reject(s.chips[0].key);
  check('叉掉前一个就轮到它', [s.title, s.dueAt], ['明天会更好 歌单', '2026-12-27T20:00']);
}
{
  const s = session('今晚八点 倒垃圾');
  s.reject(s.chips[0].key);
  check('叉掉“今晚”整段还回', [s.title, s.chips.length], ['今晚八点 倒垃圾', 0]);
  const e = session('每晚十点吃药');
  e.reject(e.chips.find((c) => c.kind === 'recurrence').key);
  check('叉掉“每晚”整段还回', [e.title, e.recurrence, e.chips.length], ['每晚十点吃药', '', 0]);
}
{
  const s = session('明天下午四点 交报告');
  s.reject(s.chips[0].key);
  check('叉掉日期仍留时刻', [s.title, s.dueAt], ['明天 交报告', '2026-12-27T16:00']);
}
{
  const s = session('明天下午四点 交报告');
  s.reject(s.chips[1].key);
  check('叉掉时刻只留日期', [s.title, s.dueAt], ['下午四点 交报告', '2026-12-28T17:30']);
}

// ---- 手动选时间与识别
{
  const s = session('明天下午四点 交报告');
  s.setManualDue('2026-12-28T16:30');
  check('手动改过听手动的，标签跟着变', [s.title, s.dueAt, s.chips.map((c) => c.label)], ['交报告', '2026-12-28T16:30', ['明天 · 周一', '16:30']]);
  s.setText('明天下午五点 交报告');
  check('之后改了时间词，听新的', s.dueAt, '2026-12-28T17:00');
}
{
  const s = session('交报告');
  s.setManualDue('2026-12-30T17:30');
  s.setText('下午四点 交报告');
  check('先选好哪天，再打几点', s.dueAt, '2026-12-30T16:00');
}

// ---- 草稿
{
  const s = new QuickParseSession({ now: () => new Date(2026, 11, 28, 10, 0) });
  s.load({ text: '明天下午四点 交报告', dueAt: '2026-12-28T16:00' });
  check('隔天打开草稿，“明天”仍指当初那天', [s.dueAt, s.chips[0].label], ['2026-12-28T16:00', '今天 · 周一']);
  s.load({ text: '明天会更好', dueAt: '2026-12-28T17:30', ignored: ['date:明天'] });
  check('草稿记得叉掉过的词', [s.title, s.chips.length], ['明天会更好', 0]);
}
{
  let now = new Date(2026, 11, 27, 12, 20);
  const s = new QuickParseSession({ now: () => now });
  s.setText('30分钟后 关火');
  const first = s.dueAt;
  now = new Date(2026, 11, 27, 12, 30);
  check('相对时间不随时钟漂移', s.dueAt, first);
}

// ---- 提交失败时还原
{
  const s = session('明天会更好 歌单');
  s.reject(s.chips[0].key);
  const snap = s.snapshot();
  s.reset();
  s.restore(snap);
  check('快照还原', [s.title, s.ignored, s.dueAt], ['明天会更好 歌单', ['date:明天'], DEFAULT]);
}

log(`${passed} 通过，${failed} 失败`);
if (failed) {
  throw new Error('quickparse 测试未通过');
}
