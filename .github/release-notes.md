这一版补齐了 Windows 的屏边抓手、抽屉式滑出收起动画和铺满整屏体验，同时给记事本加上了自由贴图与全屏看图器，也新增了可自定义的全局唤出快捷键。

### 下载

- **Windows**：`TODOT.exe`，双击就能用，不用安装。第一次打开如果弹出“Windows 已保护你的电脑”，点“更多信息”，再点“仍要运行”。
- **macOS**：`.dmg`，打开后把 TODOT 拖进“应用程序”，Apple 芯片和 Intel 通用。第一次打开会被系统拦下，到“系统设置 → 隐私与安全性”最底下点“仍要打开”。

两边的提示都是因为程序没有买开发者证书。

从 0.2.0 升上来，先在托盘或菜单栏图标上右键退出旧的，再换成新的。待办、记事本和图片都还在。

### 新的

- **Windows 屏边抓手与顺滑抽屉动画**：Windows 下贴边收起后也会留下屏边墨痕抓手，主窗口常驻系统托盘不再占任务栏页签。鼠标停在抓手上时抓手与展开的窗口并行显示，移入窗口后抓手轻柔滑回隐藏；面板沿屏边抽屉式滑出与收起，按住抓手可拖到左、右、上任意外边缘（自动跳过多屏中缝）。
- **记事本自由贴图**：支持在记事本页面里直接粘贴、拖入或选择图片，自由拖动位置、拉角缩放，随所挂文字行一起移动并与文字共享撤销；复制或导出时自动转为 Markdown 链接，图片会随备份与数据目录一起迁移。
- **统一全屏看图器**：待办附件和记事里的图片统一在全屏看图器中打开，支持缩放、拖拽查看。
- **铺满整屏与自然拖拽还原**：支持一键铺满当前屏幕 / 还原，全屏下拖标题栏会自动缩回原窗口尺寸跟随鼠标，全屏下收起顶条也会保持对应宽度。
- **全局唤出快捷键与自定义热键**：新增随时唤出 / 收起 TODOT 的全局快捷键，快速输入和唤出两组快捷键都可在设置里自由录制修改。

### 改了的

- 修复 Windows 体验全屏超时提醒弹窗及多次窗口操作后界面偶发卡死的问题。
- 修复贴边窗口展开时靠边留空条，以及反复收起展开后窗口大小和位置漂移的问题。
- 修复屏边抓手按住拖拽无响应的问题，并修正宽窗口下待办进度线与小舟对齐。

---

This release brings the floating edge handle, smooth drawer-style slide animations, and tray-only mode to Windows, adds free-floating images to the notepad with a unified full-screen image viewer, and introduces fullscreen maximize plus customizable global shortcuts. The interface is in Chinese.

- **Windows**: run `TODOT.exe`. If SmartScreen appears, choose More info → Run anyway.
- **macOS**: open the `.dmg` and drag TODOT to Applications (Apple silicon and Intel). On first launch, go to System Settings → Privacy & Security and choose Open Anyway.
- **Upgrading from 0.2.0**: quit the old copy from the tray or menu bar first. Your tasks, notes, and images stay intact.
