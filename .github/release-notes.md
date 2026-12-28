这一版给待办加上了可配置的「完成验证 / 收尾确认」流程：勾选完成时不再一划了之，可以留下一句验证结论或贴一张截图凭证，真正把每件事收好尾。

### 下载

- **Windows**：`TODOT.exe`，双击就能用，不用安装。第一次打开如果弹出“Windows 已保护你的电脑”，点“更多信息”，再点“仍要运行”。
- **macOS**：`.dmg`，打开后把 TODOT 拖进“应用程序”，Apple 芯片和 Intel 通用。第一次打开会被系统拦下，到“系统设置 → 隐私与安全性”最底下点“仍要打开”。

两边的提示都是因为程序没有买开发者证书。

从 0.3.0 升上来，先在托盘或菜单栏图标上右键退出旧的，再换成新的。待办、记事本和图片都还在，数据库会自动无感升级。

### 新的

- **完成前验证收尾弹窗**：勾选未完成待办（列表卡片、明细页右上角 `✓` 或收起顶条）时弹出收尾窗口，可填写验证结论，并支持拖拽、上传或 `Ctrl+V` 粘贴截图/文件作为凭证；支持 `Ctrl+Enter` 快速确认、`Esc` 取消。取消完成仍直接取消、不弹窗。
- **设置页自由配置**：在 `VERIFY / 完成验证` 分区中可切换触发范围（**全部任务 / 仅重点任务 / 关闭**），以及是否要求**必须填写结论或附凭证**才允许完成。
- **全链路留痕与单步撤销**：验证结论存为独立字段，在明细页、历史页卡片、全局搜索结果与每日导出文本中单独展示，凭证附件自动归档到该任务下；按 `Ctrl+Z` / 撤销可单步完整回滚完成态、验证结论、凭证附件和自动生成的下一期周期任务。

---

This release adds a configurable completion verification workflow: marking a todo as done can now prompt a closure dialog to record a verification note and attach proof screenshots or files (drag-and-drop, file picker, or `Ctrl+V`). Scope (`All` / `Important only` / `Off`) and required-field checks are configurable in Settings, and verification notes appear in Detail view, History, Global Search, and Daily Export with single-step undo. The interface is in Chinese.

- **Windows**: run `TODOT.exe`. If SmartScreen appears, choose More info → Run anyway.
- **macOS**: open the `.dmg` and drag TODOT to Applications (Apple silicon and Intel). On first launch, go to System Settings → Privacy & Security and choose Open Anyway.
- **Upgrading from 0.3.0**: quit the old copy from the tray or menu bar first. Your data upgrades automatically in place.
