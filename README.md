# Clipplayer

简体中文 · [English](./README.en.md)　|　[使用手册](./docs/guide.md) · [构建与测试](./docs/build.md) · [版本说明](./docs/release.md)

Clipplayer 是一款用本地视频学英语的 Windows 播放器。听到想记住的台词时按 **B**，播放器会保存原句、时间码、截图和一段原声。回看笔记时可以点击时间码跳回原片，也可以把台词和译文做成图片。

**0.6.0** 支持拖动右栏、切换播放列表视图和自定义卡片排版。右键点击笔记可以直接导出、制作卡片或移到回收站。Windows 用户也可以在「回放 → 输出」选择本机已安装的 LAV 和 madVR。[查看使用手册](./docs/guide.md)

点击左上角的菜单按钮切换导航宽度，点右上角的面板按钮或按 **Tab** 收起右栏。设置在左下角，深浅模式均可选海岸蓝、松林绿和琥珀橙。

![Clipplayer 蓝色海岸欢迎页与展开的左侧导航](./docs/images/player.png)

## Windows 版本

当前源码版本为 **0.6.0**。[本地构建](./docs/build.md)后可在 `dist/0.6.0/` 找到安装版和便携版。下表保留 0.5.0 公开发布文件的下载链接。

| Windows x64 | 使用方法 |
| --- | --- |
| [下载安装版 EXE](https://github.com/datouball/clipplayer/releases/download/v0.5.0/Clipplayer-0.5.0-Windows-x64-Setup.exe) | 运行安装向导，从开始菜单打开 Clipplayer。可在 Windows「已安装的应用」中卸载。 |
| [下载便携版 ZIP](https://github.com/datouball/clipplayer/releases/download/v0.5.0/Clipplayer-0.5.0-Windows-x64-Portable.zip) | 完整解压到一个新目录，双击 `Clipplayer\clipplayer.exe`。移动时请保留整个目录。 |

[全部发布文件](https://github.com/datouball/clipplayer/releases/tag/v0.5.0) · [SHA-256 校验值](https://github.com/datouball/clipplayer/releases/download/v0.5.0/SHA256SUMS.txt)

两版都包含播放库、FFmpeg、英文 Whisper 模型、双语手册和示例短片。安装向导可选简体中文或英语，播放器界面为简体中文。系统需要 [WebView2 运行时](https://developer.microsoft.com/microsoft-edge/webview2/)。当前没有 macOS 安装包。

**笔记默认存放在系统「文档」下的 `Clipplayer` 文件夹。** 便携版也使用这个位置。更换电脑时请另外备份整个笔记本和原视频。卸载程序会保留笔记。

## 用示例做一张台词卡

<img src="./docs/images/card.png" alt="示例短片 Dusk 在第 2 秒生成的台词卡" width="245" align="right">

1. 点击「播放示例」。听到 *We made it just in time.* 时按 **B**。错过了也可以在「字幕轨」右键点击这句，选择「创建笔记」。
2. 打开右侧的「笔记」，回听原声，填入「我们刚好赶上了。」。按 **[** 或 **]** 跳到上一句或下一句，按 **R** 反复听当前句。
3. 点击「制作卡片」，选择模板和画幅。点击「导出 PNG」保存到笔记的 `assets` 文件夹，或点「复制图片」直接粘贴。

### 继续使用

- **按集播放**　拖入视频即可按文件名数字顺序浏览同目录剧集。程序记住列表和各集进度。按 **Tab** 收起右栏，按 **Ctrl+,** 打开设置。
- **校对字幕**　按 **Ctrl+L** 加载外挂字幕。没有文本字幕时可使用本地英文转写或 Windows OCR。自动转写和翻译默认关闭。[识别与翻译设置](./docs/guide.md#识别与翻译)
- **管理笔记**　在「设置 → 笔记与学习」选择笔记目录。可以用外部编辑器修改 Markdown，SQLite 索引可重建。[目录结构与迁移](./docs/guide.md#本地笔记和索引)
- **制作闪卡**　在笔记原句里选中词语并点击「选词制卡」。在「闪卡」页批量导出 Anki 牌组、TSV、PNG 或 JPG。[查看操作步骤](./docs/guide.md#选词制卡和批量导出)
- **两人共看**　双方各自打开同一份视频，通过私下交换的口令同步进度和聊天。连接期间新建的笔记会自动共享，历史笔记逐条选择，个人笔记保留在本机。[共看与共享范围](./docs/guide.md#一起看)

<br clear="all">

[全部快捷键](./docs/guide.md#默认操作) · [常见问题](./docs/release.md) · [技术与第三方组件](./docs/build.md) · [早期设计稿](./DESIGN.md) · [反馈问题](https://github.com/datouball/clipplayer/issues)
