# Clipplayer 0.6.0 · Windows x64

[中文使用手册](./guide.md) · [English guide](./guide.en.md)

## 简体中文

常用这台电脑请选择 **Setup.exe**。免安装请选择 **Portable.zip**，完整解压后运行 `Clipplayer\clipplayer.exe`。两版均包含示例视频和本地英文语音模型。安装向导支持中英文，播放器界面为简体中文。

- 从右上角展开右栏，拖动分隔条调整宽度。播放列表支持缩略图、详细信息和紧凑列表。右栏和底栏都能切换音轨、字幕。
- 全屏时去掉窗口描边，控制栏在鼠标静止约两秒后自动收起。两侧面板和主题切换有过渡动画。深浅模式各有海岸蓝、松林绿和琥珀橙三套配色。
- 按 **B** 保存台词、时间码、截图和原声。各面板提供右键菜单。笔记可导出 Markdown 或带素材的 ZIP、移入回收站、恢复或前往卡片工作室。可在「笔记与学习」中指定目录。
- 在卡片工作室自定义画幅，拖动和缩放图层，为不同文字分别设置字体、字号、颜色和对齐方式。命名保存后可用于新笔记。
- 保留默认 libmpv、NVIDIA NVDEC 和 D3D11VA 选项。可选本机注册的 64 位 LAV + EVR 或 LAV + madVR，画面字幕需要 DirectVobSub。程序不附带这些第三方滤镜。

升级前请关闭旧版，备份「文档」下的 `Clipplayer` 或自选笔记目录。便携版请解压到新文件夹。启动失败时先检查是否完整解压并安装了 [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。OCR 需要对应的 Windows 识别语言。若字幕列表为空，请尝试加载文本字幕。

## English

Choose **Setup.exe** for a Start menu entry, or extract **Portable.zip** and run `Clipplayer\clipplayer.exe`. Both packages include the sample and a local English speech model. The installer is bilingual. The player UI is in Simplified Chinese.

- Toggle the sidebar at the top right, drag to resize and switch between thumbnails, details and a compact list. Select audio and subtitle tracks from the sidebar or bottom bar.
- Fullscreen drops the window border and hides idle controls even when paused. Both side panels and theme changes are animated. Light and dark modes offer blue, green and amber palettes.
- Press **B** to save a line. Right-click a note to export Markdown or a ZIP with media, open the studio or recycle it. Restore notes and choose the notebook folder in **笔记与学习**.
- Drag and resize card layers, change canvas dimensions and customize fonts, sizes, alignment and colors. Save named presets for future notes.
- The default libmpv path includes NVIDIA NVDEC and D3D11VA options. Optional DirectShow output uses installed 64-bit LAV with EVR or madVR, plus DirectVobSub for on-screen subtitles. These third-party filters are installed separately.

Close the old version before upgrading. Back up Documents → Clipplayer or your custom notebook. Extract each portable release into a fresh folder. If startup fails, check that extraction completed and [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) is installed. OCR needs the relevant Windows recognition language. If the subtitle list is empty, try a text track.

## SHA-256

在下载目录运行以下命令，将结果与 `SHA256SUMS.txt` 对照。Run this in your download folder and compare the result with `SHA256SUMS.txt`.

```powershell
Get-FileHash .\Clipplayer-0.6.0-Windows-x64-*
```
