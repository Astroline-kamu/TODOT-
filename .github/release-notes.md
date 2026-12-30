这版给水墨点了颜色：该看哪儿，一眼就能看到。记事本里的代码有了高亮，拖窗口边也不闪了。

### 下载

- **Windows**：`TODOT.exe`，双击就能用，不用安装。第一次打开如果弹出“Windows 已保护你的电脑”，点“更多信息”，再点“仍要运行”。
- **macOS**：`.dmg`，打开后把 TODOT 拖进“应用程序”，Apple 芯片和 Intel 通用。第一次打开会被系统拦下，到“系统设置 → 隐私与安全性”最底下点“仍要打开”。

两边的提示都是因为程序没有买开发者证书。

从旧版升上来，先在托盘或菜单栏图标上右键退出旧的，再换成新的。待办、记事本和图片都还在。0.3.2 起会自己提醒有新版，更早的版本不会，要手动换。

### 新的

- **待办按远近上色**：过了点的是红，两小时内到点的是黄，今天晚些时候的是青，再往后的还是墨色。做完的是绿。
- **记事本里的重点**：单独一短行会当成小标题，不用打 `#`。`【还空着的】`、`（估）`、`待确认` 这类没定的地方垫一层黄，补上就没了。只改样子，存的和导出的还是你写的原文。
- **代码高亮**：代码块按语言上色，在围栏后面写上 `java`、`sql`、`js` 这样的名字就行，不写也会照样子猜。想留白就写 `text`。
- **改期看得见**：每条待办记着开始、初定、最终、完成四个时间，改过截止也留着最初定的那个，延了多久写在旁边。“复盘趋势”里的准时，按最初定的时间算。
- **超期多久**：过了点的待办直接标出超了几分钟、几小时还是几天。

### 修好的

- **拖窗口边时闪烁**：背后的山不再左右蹦。Windows 上拖的时候毛玻璃会先换成实底，松手再透回来。

---

Colour comes to the ink: a glance now tells you where to look. The interface is in Chinese.

- **Tasks by urgency**: red when overdue, yellow within two hours, blue for later today, ink for anything further away, green when done.
- **Notepad**: a short line on its own reads as a heading, unsettled bits such as `【…】` or `（估）` sit on yellow, and code blocks are syntax-highlighted. The saved text and exports are unchanged.
- **Postponements**: each task keeps its start, first due, current due and finish times, and the review counts "on time" against the first due time. Overdue tasks show by how much.
- **Fixed**: the scenery no longer jumps while you resize the window. On Windows the glass turns solid during the drag and comes back when you let go.

Installing:

- **Windows**: run `TODOT.exe`. If SmartScreen appears, choose More info → Run anyway.
- **macOS**: open the `.dmg` and drag TODOT to Applications (Apple silicon and Intel). On first launch, go to System Settings → Privacy & Security and choose Open Anyway.
- **Upgrading**: quit the old copy from the tray or menu bar first. Your data stays where it is. Versions from 0.3.2 on tell you about new releases; older ones have to be replaced by hand.
