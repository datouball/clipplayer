# Clipplayer | Turn the shows you watch into your own English library

Save a line, a still and the original audio in one click. Learn English in context.

[简体中文](./README.md) · English　|　[User guide](./docs/guide.en.md) · [Build and test](./docs/build.md) · [Release notes](./docs/release.md)

Clipplayer is a Windows video player for learning English from local files. Press **B** when you hear a line worth keeping. The player saves the subtitle text, timestamp, a still frame and a short audio clip. Click the timestamp to replay the scene, or turn the line and your translation into a picture card.

**Version 0.6.1** adds offline word and phrase lookup, bilingual text tracks and episode reports. Press **B** during a line or within 1.5 seconds after it ends. Correct or undo the capture, replay the original audio, or include it in Anki exports. [User guide](./docs/guide.en.md)

Use the top-left menu button to expand the navigation or show only icons. Click the top-right panel button or press **Tab** to toggle the sidebar. Settings stays at the bottom left. Both light and dark modes offer blue, green and amber palettes.

![Clipplayer showing the coastal welcome screen and expanded navigation](./docs/images/player.png)

## Windows builds

This source tree builds **0.6.1**. Follow the [build guide](./docs/build.md) to create the installer and portable ZIP in `dist/0.6.1/`.

| Windows x64 | How to start |
| --- | --- |
| [Installer · EXE](https://github.com/datouball/clipplayer/releases/download/v0.6.1/Clipplayer-0.6.1-Windows-x64-Setup.exe) | Run the wizard and open Clipplayer from Start. Uninstall through Windows Settings → Installed apps. |
| [Portable · ZIP](https://github.com/datouball/clipplayer/releases/download/v0.6.1/Clipplayer-0.6.1-Windows-x64-Portable.zip) | Extract the entire archive into a new folder. Run `Clipplayer\clipplayer.exe` and keep the folder together. |

[All release assets](https://github.com/datouball/clipplayer/releases/latest) · [SHA-256 checksums](https://github.com/datouball/clipplayer/releases/download/v0.6.1/SHA256SUMS.txt)

Both packages include libmpv, FFmpeg, an English Whisper model, bilingual guides and a sample video. The installer offers English and Simplified Chinese. **The player interface is in Simplified Chinese.** The English guide includes the Chinese button labels. Windows needs the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). There is no macOS build for this release.

Both editions save notes in **Documents → Clipplayer**, outside the program folder. You can also save notes next to each video or in a folder of your choice. Back up the notebook, external .clipplayer folders and original videos together. Uninstalling leaves your notes in place.

## Make a card with the sample

<img src="./docs/images/card.png" alt="A card made two seconds into the Dusk sample" width="245" align="right">

1. Click **播放示例** (Play sample). Press **B** when you hear *We made it just in time.* If you missed it, right-click the line in **字幕学习** (Subtitle study) and choose **创建笔记** (Create note).
2. Open **笔记** (Notes), check the translation and replay the sentence or surrounding dialogue. Use **[** and **]** to move between lines and **R** to loop the current line.
3. Click **制作卡片** (Make card). Choose a layout and aspect ratio, then **导出 PNG** to save to the note’s `assets` folder or **复制图片** to copy it.

### Look up a phrase while watching

Drag across *just in time* in **字幕学习** for an offline definition. Choose **加入生词本** to save the expression as a flashcard with its original example. **双轨** aligns a second subtitle file with the main track.

![Phrase lookup in the player](./docs/images/lookup.png)

### More ways to study

- **Watch a series.** Drop in a file to list nearby episodes in numeric order. Clipplayer remembers the playlist and progress. **Tab** hides the sidebar. **Ctrl+,** opens settings.
- **Correct a line.** Load external subtitles with **Ctrl+L**. Try local English transcription or Windows OCR if there is no text track. Automatic transcription and translation are off by default. [Recognition and translation](./docs/guide.en.md#recognition-and-translation)
- **Edit outside the player.** Each note is a Markdown file. The SQLite search index can be rebuilt. [Storage and backups](./docs/guide.en.md#storage-and-backups)
- **Make flashcards.** Select a term in a saved line and click **选词制卡**. Review the original dialogue and export Anki packages with audio and optional stills, TSV, PNG or JPG from **闪卡与生词本**. [Flashcard guide](./docs/guide.en.md#vocabulary-flashcards)
- **Watch together.** Open the same file on both PCs and share a private invitation. New notes are shared during the session. You choose which older notes to share. Personal notes stay local. [Sharing and chat](./docs/guide.en.md#watch-together)

<br clear="all">

[Keyboard shortcuts](./docs/guide.en.md#keyboard-shortcuts) · [Troubleshooting](./docs/release.md) · [Components and credits](./docs/build.md) · [Original design in Chinese](./DESIGN.md) · [Report an issue](https://github.com/datouball/clipplayer/issues)
