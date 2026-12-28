<div align="center">

# TODOT

[English](README.md) | **简体中文**

*事有回环，以终为始，有始有终方能成事。*

[![Rust](https://img.shields.io/badge/Rust-1.95%2B-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri)](https://v2.tauri.app/)
[![SQLite](https://img.shields.io/badge/Storage-Local%20SQLite-003B57?style=flat-square&logo=sqlite)](https://www.sqlite.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-7FB2C9?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS-555?style=flat-square)](#从源码构建)

</div>

---

## 为什么叫 `TODOT`？

`T-O-D-O-T` 是一个**回文（Palindrome）**——前起 `TODO`（起念、记录），后以 `T` 收束成环。

取此回环，源于一个简单的愿景：**以终为始，事情有始有终，才能成事。** 记下一件事的那一刻，它的截止刻度与终局便已锚定；没做完的事不会随日落悄悄消失，而是跨天留在顶部「遗留未完成」；到期必有提醒，落幕必留归档。

**TODOT** 基于 **Rust + Tauri v2 + SQLite** 构建，是一款本地优先、常驻桌面的轻量待办与标签记事本，整扇窗是一幅安静的「**水墨**」。

**[下载最新版](https://github.com/Astroline-kamu/TODOT-/releases/latest)** · Windows / macOS

---

## 核心特性

### 桌面常驻美学与顺手交互
- **水墨外观**：宣纸（浅）/ 夜墨（深）两种天色，切换时墨滴或清水落在纸上洇满整扇窗；待办越多山越浓，各区磨砂按「墨分五色」有糊有清；搭配霞鹜文楷（`LXGW WenKai`）与等宽字体、Windows 11 亚克力 / macOS 毛玻璃与实底自由切换、丝滑的收起单行条动画（`580 ↔ 90px`）。
- **一笔时间**：
  - 顶部一天就是一笔：起笔饱满，越到晚上越飞白，一轮红日顺着它从早走到晚。
  - 每张任务卡片底部也有细细一笔，上头一舟一人，划到哪儿，就是从创建到截止过了多少；到点还没做完就靠在对岸，重点待办是朱砂色。远近几层山像坐在船上看那样一直往左退、近的快远的慢，底下的水起着细波，山间有雾在走，偶尔过一行雁。
- **屏幕边缘自动吸附收起 & 四角自由缩放**：拖到任意屏幕的左 / 右 / 上边缘自动贴边吸附，移开鼠标就收成一小条墨痕，画着今天过了多少、还剩几件。它跟着鼠标换屏，碰一下就在那儿展开；挡着东西了就按住它拖走，左、右、上三条边从头到尾都能放（两块屏中间那条接缝不算边）；按住四角即可自由拖大/拖小并持久化记忆尺寸。
- **换桌面也跟着**（macOS）：左右划换桌面，或者别的软件占满全屏，清单、弹窗和提醒都还在眼前。

### 瞬时记录与原生剪贴板附件
- **`Ctrl + Space` 类 macOS Spotlight 屏幕中心弹窗**：跨平台原生全局快捷键（Windows `RegisterHotKey` / macOS Carbon，可在设置页自定义录制），在当前工作的显示器屏幕中心上方瞬时弹出。点空白处或按 `Esc` 收起，未提交的文字、时间、重点标记与粘贴的附件全部持久化落盘，关闭软件重启仍完整保留。
- **哪儿都能唤出 TODOT**：按 `Ctrl + Shift + Space`，清单就到最前面，光标放好等着打字，藏起来的、收成一条的、贴在屏边的都一样。再按一次变回原来的样子，键盘还给刚才用的软件。
- **快捷键自己定**：设置里列着两个全局快捷键，还有搜索、记事开新的一页、转成待办。点一下再按新的组合就换好，撞上别的会说明和谁撞了，退格键停用，也能一次全部恢复默认。
- **智能自适应大输入框**：短文字保持 `36px` 单行紧凑条，输入变长或 `Shift + Enter` 换行时自动平滑展开为全宽多行框（不打断中文输入法，且自动将首行存为标题、后续行写入明细）。
- **剪贴板图片与文件直粘**：在主界面、明细页或 Spotlight 弹窗直接 `Ctrl + V` / `Cmd + V`，即可粘贴截图（`PNG` / `CF_DIB`）或资源管理器 / Finder 复制的单个/多个本地文件（零拷贝落盘），支持拖拽上传与点击调用系统默认程序打开。

### 精准时间管理、全屏警示与闭环
- **自研 24 小时制时间选择器 + 内置月历**：彻底告别难用的浏览器原生 `datetime-local`，提供支持鼠标滚轮与 4 位数字盲打自动跳格的 `HH:MM` 拨盘、高频日期胶囊（今天 / 明天 / 后天 / 下周一）、主题自适应内置月历、`2×4` 常用时刻矩阵以及相对此刻快捷项（`30分后 / 1小时后 / 2小时后 / ±1天`）。修改页里平时只有三个词：哪天、几点、重不重复，点哪个改哪个，选完自己收回去。
- **过 `17:30` 自动顺延**：新建任务默认截止 `17:30`，当前时间超过 `17:30` 自动顺延至**明天 `17:30`**。
- **到期全屏提醒**：到点还没做完时，当前工作屏幕的四边先铺一圈纸的留白，墨再洇进来积成一圈、一浓一淡地呼吸（深色桌面上也看得清），底下起一道山、惊起一行雁，配两声克制的提示音；中间的纸条上可以一键**标记完成**、**延后 15 分钟**、**打开清单**或按 `Esc` 消除并返回原窗口。
- **周期重复任务**：支持按「每日 / 工作日 / 每周」重复，勾选完成时自动生成下一期。

### 标签页记事本、跨天检索与数据复盘
- **Tag 标签页记事本（`记事`）**：横向 Tag 页签形态（默认 `随记`，`Ctrl+N` 直接开新的一页、名字取自第一行，点 `+` 先起名再写，双击改名、点 `×` 软删可撤销），照 Markdown 的写法打字，写完当场排好：标题、粗体、斜体、标亮、列表、待办框、引用、表格、代码、链接都直接看到样子，光标挪到哪儿，哪儿才露出原来的记号，存下来的始终是 Markdown 原文。列表回车自动续、编号自动顺延，每页各有自己的撤销记录，自动防抖增量保存、以及选中内容一键「转待办」。
- **每日留存、趋势复盘与导出**：
  - 跨天未完成任务常驻顶部「遗留未完成」区块，直到闭环完成。
  - **历史视图（`历史`）**完整保留每日数据，内置 **7 天 / 30 天纯 SVG 复盘趋势图**，任意一天都能单独导出。
  - **导出**分两种，今天的清单、过去某一天、记事本的一页都一样：直接到剪贴板（适合贴进日报），或存成 `.txt / .md`，文件夹自己挑。
  - **`Ctrl + F` 跨天全局检索**：按标题、明细、附件文件名实时筛选并高亮匹配项。
- **本地优先与工程基线**：
  - 数据全部保存在本地 SQLite（WAL 模式 + 单条增量写入 + 退出自动 `WAL checkpoint`），Windows 默认 `D:\TODOT`（不可用时回退 `%APPDATA%\TODOT`），macOS 默认 `~/Documents/TODOT`，支持在设置页随时切换目录并自动迁移数据与附件。
  - 内置 **15 步撤销栈**、**一键完整备份**、**系统级防双开单实例保护**与**跨平台开机自启**。

---

## 常用快捷键

| 快捷键 | 生效范围 | 功能说明 |
| --- | --- | --- |
| `Ctrl + Space` *（可自定义）* | 全局任意软件 | 唤起 / 收起屏幕中心 Spotlight 快速输入弹窗 |
| `Ctrl + Shift + Space` *（可自定义）* | 全局任意软件 | 唤出 / 收起 TODOT |
| `Enter` / `Shift + Enter` | 主输入框 / Spotlight | 提交创建 / 换行（首行存标题，次行起自动写入明细） |
| `Ctrl + V` / `Cmd + V` | 主界面 / 明细页 / Spotlight | 直接粘贴剪贴板截图或资源管理器 / Finder 复制的文件 |
| `Ctrl + F` / `Cmd + F` *（可自定义）* | 主窗口 | 打开跨天全局搜索与筛选 |
| `Alt + ←` / `Alt + →` | 明细页 | 快速切换上一条 / 下一条待办 |
| `Ctrl + Z` / `Cmd + Z` | 主窗口 | 撤销操作（最多 15 步） |
| `Ctrl + N` / `Cmd + N` *（可自定义）* | 主窗口 | 记事本开新的一页 |
| `Enter` | 标签页记事本 | 接着列（`-` `*` `+`、`1.` `1)` `1、`、`- [ ]`、`>`），后面的编号跟着顺延；空着再按一次退出列表 |
| `Tab` / `Shift + Tab` | 标签页记事本 | 缩进 / 退回，下级一起走 |
| `Ctrl + Enter` | 标签页记事本 | 打勾 / 取消 `- [ ]`（点方框也行），普通行先变成待办框 |
| `Alt + ↑` / `Alt + ↓` | 标签页记事本 | 把这一行往上 / 往下挪 |
| `Ctrl + Shift + 7` / `8` / `9` | 标签页记事本 | 换成编号 / 圆点 / 待办框列表，再按一次去掉 |
| `Ctrl + B` / `I` / `E` / `K` | 标签页记事本 | 粗体 / 斜体 / 行内代码 / 链接（macOS 用 `Cmd`）；选中字再敲 `*` `_` `` ` `` `~` `=` 也会套上去 |
| `Ctrl + Shift + X` / `H` | 标签页记事本 | 划掉 / 标亮 |
| `Ctrl + Tab`、`Ctrl + 1`–`9` | 标签页记事本 | 下一页（加 `Shift` 上一页）/ 直接跳到第几页 |
| `F2` | 标签页记事本 | 给这页改名 |
| `Ctrl + Shift + Enter` *（可自定义）* | 标签页记事本 | 选中的字或当前行转成待办 |
| `Esc` | 各弹窗 / 子视图 | 逐层收起选择器、预览层或返回主清单 |

---

## 目录结构

```text
.
├── app/                   # Rust + Tauri v2 桌面端主工程
│   ├── src/
│   │   ├── main.rs        # 程序入口
│   │   ├── lib.rs         # 窗口生命周期、托盘菜单与 IPC 命令注册
│   │   ├── instance.rs    # 跨平台防双开单实例锁与已有窗口唤起
│   │   ├── autostart.rs   # Windows 注册表 / macOS LaunchAgents 开机自启
│   │   ├── storage.rs     # SQLite WAL 存储、增量读写、备份、导出与 Tag 记事
│   │   ├── hotkey.rs      # 原生 Win32 / macOS Carbon 全局快捷键监听
│   │   ├── spotlight.rs   # 屏幕中心 Spotlight 快速输入弹窗调度
│   │   ├── screen.rs      # macOS：窗口跟着正在用的屏幕和每张桌面走
│   │   ├── dock.rs        # 屏幕边缘自动吸附与悬停划出引擎
│   │   ├── edge.rs        # macOS：能拖着换地方的屏边墨痕
│   │   ├── edge_win.rs    # Windows：同一道墨痕的 Win32 写法
│   │   ├── alert.rs       # 后台到期巡检与全屏水墨提醒
│   │   ├── clipboard.rs   # 原生剪贴板图片与文件列表读取
│   │   └── models.rs      # 前后端通信数据结构
│   └── ui/                # 零框架原生 HTML / CSS / JS 界面
└── prototype/             # 早期独立 HTML 原型（参考留档）
```

---

## 从源码构建

### 环境要求
- **Rust** `1.95+`（请保留 `app/Cargo.lock` 以确保依赖版本可复现）
- **Windows**：Visual Studio Build Tools（MSVC）与 WebView2 Runtime（Win10/11 默认内置）
- **macOS**：Xcode Command Line Tools（`xcode-select --install`）

### 测试与发布编译

```bash
cd app

# 运行单元测试
cargo test --lib

# 编译优化后的发布版程序
cargo build --release
```

产物位置：
- **Windows**：`app/target/release/TODOT.exe`
- **macOS**：`app/target/release/TODOT`（或使用 `cargo tauri build` 打包 `.app / .dmg`）

**不想自己编**：到 [Releases 页](https://github.com/Astroline-kamu/TODOT-/releases/latest) 直接下。想要还没发布的最新改动，每次推送到 `main`，GitHub 也会测好、编好一份，在 [Actions 页](https://github.com/Astroline-kamu/TODOT-/actions/workflows/build.yml) 最新一次的最底下（要登录 GitHub，保留 30 天）：
- **Windows**：`TODOT.exe`，双击就能用，不用安装。
- **macOS**：打开 `.dmg`，把 TODOT 拖进「应用程序」。Apple 芯片和 Intel 通用。没有 Apple 开发者签名，第一次打开会被系统拦下，到「系统设置 → 隐私与安全性」最底下点「仍要打开」。

> **字体建议**：推荐在系统安装 [霞鹜文楷 (LXGW WenKai)](https://github.com/lxgw/LxgwWenKai) 及 `LXGW WenKai Mono` 以获得最佳排版观感（未安装时会自动优雅回退系统字体）。

---

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
