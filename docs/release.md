# Clipplayer 0.6.1 · Windows x64

[中文使用手册](https://github.com/datouball/clipplayer/blob/v0.6.1/docs/guide.md) · [English guide](https://github.com/datouball/clipplayer/blob/v0.6.1/docs/guide.en.md)

## 简体中文

常用这台电脑请选择 **Setup.exe**。免安装请选择 **Portable.zip**，完整解压后运行 `Clipplayer\clipplayer.exe`。两版均包含示例视频和本地英文语音模型。安装向导支持中英文，播放器界面为简体中文。

- 蓝色「收藏台词」按钮沿用 **B** 快捷键。字幕间隙可匹配上一句，保存后可纠错、回听、撤销。重复收藏前会提示。
- 「字幕学习」支持离线英汉查词、拖选短语、加入生词本和制卡。可自动分开中英文，加载第二份字幕，分别调整两种语言的字号、颜色和位置，按住 **Alt** 查看隐藏译文。
- 有字幕时间时保存单句原声，同时保留约 8 秒的上下文。可手动裁剪单句，导出 Anki 时选择剧照和原声。无字幕时可直接本地识别。整句翻译服务尚未配置时提供设置指引。
- 「学习报告」按集统计观看、收藏、词语和回听。可连续播放收藏的原声，或开始本集练习。
- 新笔记可保存在笔记本、视频旁或自选文件夹。搬动视频时请一起带上同名的 .clipplayer 文件夹。打开移动过的影片会尝试按采样指纹恢复关联，旧笔记可手动定位或批量匹配。迁移后可检查资源完整性。

升级前请关闭旧版，备份「文档」下的 `Clipplayer` 或自选笔记目录。便携版请解压到新文件夹。启动失败时先检查是否完整解压并安装了 [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)。OCR 需要对应的 Windows 识别语言。若字幕列表为空，请尝试加载文本字幕。

## English

Choose **Setup.exe** for a Start menu entry, or extract **Portable.zip** and run `Clipplayer\clipplayer.exe`. Both packages include the sample and a local English speech model. The installer is bilingual. The player UI is in Simplified Chinese.

- Press **B** or click the blue button to save a line. Short subtitle gaps, duplicate warnings, quick corrections and undo are supported.
- Look up words or selected phrases offline and make flashcards directly from subtitles. Separate English and Chinese, add a second timed file or hold **Alt** to reveal a hidden translation.
- Keep sentence audio and surrounding dialogue. Trim clips, include sound and stills in Anki exports or use local transcription when no subtitle is available.
- Episode reports show viewing time, saved lines, vocabulary and replay activity. Listen to the clips in order or practice them in the app.
- Save notes in the notebook, beside the movie or in a custom folder. Keep the .clipplayer folder with the video. Check missing assets, match a moved video by fingerprint or preview a directory change.

Close the old version before upgrading. Back up Documents → Clipplayer or your custom notebook. Extract each portable release into a fresh folder. If startup fails, check that extraction completed and [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) is installed. OCR needs the relevant Windows recognition language. If the subtitle list is empty, try a text track.

## SHA-256

在下载目录运行以下命令，将结果与 `SHA256SUMS.txt` 对照。Run this in your download folder and compare the result with `SHA256SUMS.txt`.

```powershell
Get-FileHash .\Clipplayer-0.6.1-Windows-x64-*
```
