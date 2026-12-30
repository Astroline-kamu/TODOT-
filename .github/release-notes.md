记事本不再自己猜着上色了。想让哪几个字带颜色，自己选、自己点。

### 下载

- **Windows**：`TODOT.exe`，双击就能用，不用安装。第一次打开如果弹出“Windows 已保护你的电脑”，点“更多信息”，再点“仍要运行”。
- **macOS**：`.dmg`，打开后把 TODOT 拖进“应用程序”，Apple 芯片和 Intel 通用。第一次打开会被系统拦下，到“系统设置 → 隐私与安全性”最底下点“仍要打开”。

两边的提示都是因为程序没有买开发者证书。

从旧版升上来，先在托盘或菜单栏图标上右键退出旧的，再换成新的。待办、记事本和图片都还在。0.3.2 起会自己提醒有新版，更早的版本不会，要手动换。

### 新的

- **自己上颜色**：在记事本里选中几个字，点底栏的红、绿、蓝就染上，点别的颜色直接换，再点同一个就褪掉。没选字也能点，接着打的字会带颜色。标题、列表、链接、表格里都能用，代码块除外。
- **存成文字**：颜色在正文里写作 `[字]{红}`、`{绿}`、`{蓝}`，手打也行，光标碰到才露出来。导出时换成 `<font>`，认这个写法的软件里也有颜色，贴回来还能认。

### 拿掉的

- **猜出来的颜色**：0.3.4 会把单独的短行当成小标题染蓝，给 `【……】`、`（估）` 垫黄，把冒号前的词加粗，这些都没了。你自己打的 `#` 标题、列表和代码高亮照旧。以前写的内容一个字没动。

---

The notepad no longer guesses what to colour. You pick the words and the colour yourself. The interface is in Chinese.

- **Colour by hand**: select some words and click red, green or blue in the bottom bar. Another colour replaces it, the same one again clears it. It works in headings, lists, links and tables, but not in code blocks.
- **Stored as text**: colour is saved as `[words]{红}` (`{绿}` green, `{蓝}` blue), which you can also type. Exports use `<font>`, and pasting that back restores the colour.
- **Removed**: 0.3.4 turned short lines into blue headings, put yellow behind bits such as `【…】` or `（估）`, and made words before a colon bold. All of that is gone. `#` headings, lists and code highlighting stay, and nothing you wrote has changed.

Installing:

- **Windows**: run `TODOT.exe`. If SmartScreen appears, choose More info → Run anyway.
- **macOS**: open the `.dmg` and drag TODOT to Applications (Apple silicon and Intel). On first launch, go to System Settings → Privacy & Security and choose Open Anyway.
- **Upgrading**: quit the old copy from the tray or menu bar first. Your data stays where it is. Versions from 0.3.2 on tell you about new releases; older ones have to be replaced by hand.
