# Clipplayer 0.4.0 · Windows x64

[中文使用手册](https://github.com/datouball/clipplayer/blob/v0.4.0/docs/guide.md) · [English guide](https://github.com/datouball/clipplayer/blob/v0.4.0/docs/guide.en.md)

## 简体中文

常用这台电脑请选择 **Setup.exe**。免安装请选择 **Portable.zip**，完整解压后运行 `Clipplayer\clipplayer.exe`。两版均包含示例视频和本地英文语音模型。安装向导支持中英文，播放器界面为简体中文。

- 按 **B** 记录台词、时间码、截图和原声，校对后导出图片卡片。也可以在字幕列表里右键创建笔记。
- 支持播放列表、断点续播、字幕样式预览、快捷键、音视频滤镜、截图和设备采集。
- 双方各自打开相同的视频即可一起看，支持同步播放、带时间码的聊天和共享笔记。连接期间的新打点会自动共享。

升级前请关闭旧版，备份「文档」下的 `Clipplayer` 或自选笔记目录。便携版请解压到新文件夹。启动失败时先检查是否完整解压并安装了 [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。OCR 需要对应的 Windows 识别语言。若字幕列表为空，请尝试加载文本字幕。

## English

Choose **Setup.exe** for a Start menu entry, or extract **Portable.zip** and run `Clipplayer\clipplayer.exe`. Both packages include the sample and a local English speech model. The installer is bilingual. The player UI is in Simplified Chinese.

- Press **B** to keep a quote, timestamp, frame and audio. Review the note and export a picture card. You can also right-click a subtitle to create a note.
- Resume episodes, preview subtitle styles, customize shortcuts and filters, capture frames and record from devices.
- Watch the same local video with one partner, sync playback and chat at specific timestamps. New marks are shared automatically while connected.

Close the old version before upgrading. Back up Documents → Clipplayer or your custom notebook. Extract each portable release into a fresh folder. If startup fails, check that extraction completed and [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) is installed. OCR needs the relevant Windows recognition language. If the subtitle list is empty, try a text track.

## SHA-256

在下载目录运行以下命令，将结果与 `SHA256SUMS.txt` 对照。Run this in your download folder and compare the result with `SHA256SUMS.txt`.

```powershell
Get-FileHash .\Clipplayer-0.4.0-Windows-x64-*
```
