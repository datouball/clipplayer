# Clipplayer 0.6.1 user guide

[Home](../README.en.md) · [中文使用手册](./guide.md) · [Installation and troubleshooting](./release.md)

Use the top-left menu button to show or hide labels in the left navigation. Clipplayer remembers this choice and hides the navigation in fullscreen.

## From a line to a card

1. Open Clipplayer from Start or run `clipplayer.exe` in the extracted portable folder. Click **播放示例** (Play sample), drag in a video or press **Ctrl+O**. The track menu at the bottom right selects audio and subtitles. **Ctrl+L** loads an external subtitle file.
2. Press **B** or click the blue **收藏台词** button. The active subtitle takes precedence. For 1.5 seconds after a line ends, the previous line is available until a new one starts. The confirmation bar offers previous and next lines, playback, editing and undo. Use **再存一份** to save a duplicate. Click a timestamp in **字幕学习** to seek, or the bookmark to capture without seeking.
3. In **笔记** (Notes), open a note to join neighboring lines, replay audio, change the frame, translate the quote or explain a phrase. Moving the frame preserves the original mark time. Click a timestamp to return to the video. Changes save automatically. **Ctrl+S** saves immediately.
4. Click **制作卡片** (Make card). Choose a Polaroid, widescreen or magazine layout and a 1:1, 4:5, 3:4 or 16:9 aspect ratio. Select up to three vocabulary entries. Changing the quote here also updates the note.
5. **导出 PNG** writes an image under `assets`, replacing the previous export for that note. **复制图片** copies the image to the clipboard. The folder icon in the header opens the notebook.

![Correct a saved line, listen, edit or undo](./images/capture.png)

### Custom card layouts

Open **卡片工作室 → 自定义布局**. Select the still, quote, translation, vocabulary, credit or timestamp on the canvas or in **图层**. Drag to move it and use the bottom-right handle to resize. Arrow keys move the layer one pixel. Hold Shift for ten pixels. You can also enter the exact X, Y, width and height.

Choose a preset size or enter 240–4096 pixels for each dimension. Set a system font, size, weight, color and alignment for each text layer. Turn content on or off under **卡片内容**. Enlarge a box or reduce the font size if text overflows. Selection outlines stay out of the exported PNG.

Click **存为模板** to name and reuse the layout. Select it in **设置 → 笔记与学习 → 默认卡片** to use it with new notes. Presets store layout and visibility options. Each note keeps a snapshot so updating or deleting a preset leaves existing cards intact.

The reset button next to **图层** restores only the selected layer. For a named preset, the saved position, size and font size are scaled to your current canvas. Click **撤销** below the preview to undo a layout change.

![Selecting the quote layer in the card studio](./images/studio.png)

## Subtitle study and offline lookup

Play the sample and drag across *just in time* in **字幕学习**. Hover to preview a word, click to pause and see details, or select a phrase. **加入生词本** saves a vocabulary card with the original example. **制作闪卡** lets you edit the definition first. If the full phrase is unavailable, individual word definitions are labeled separately.

![Offline phrase lookup and bilingual captions](./images/lookup.png)

Choose English, Chinese, both, English with hold-to-reveal Chinese (**Alt**), original subtitles or no subtitles. Hidden translations are still available for notes. **设置 → 字幕 → 双语显示与查词** controls size, color and vertical position per language, hover delay and automatic resume. The original text is available in the note. DirectShow needs DirectVobSub to render captions and may briefly rebuffer on a language change.

Load the main text track with **Ctrl+L** and use **双轨** for the second file. You can also drag both subtitle files into the player together. Alignment uses the primary timeline and overlapping intervals. Positive offsets delay the second file. Different cuts may require further adjustment. Image subtitles and text burned into the picture require OCR or transcription.

Each timed note keeps the sentence with 120 ms of lead-in and 160 ms of tail, plus up to eight seconds of surrounding dialogue. The video boundaries limit the available recording. **裁剪原声** takes absolute start and end times in seconds, up to 120 seconds apart. The original video is unchanged.

## Vocabulary flashcards

Open a saved note, select *just in time* in *We made it just in time.* and click **选词制卡**. You can also select the text inside the dialog. Enter an optional definition or use the suggested one from a matching vocabulary line. Click **保存闪卡**. Repeat for another phrase in the same line. Click a saved term under the quote to edit or delete it.

Open **闪卡与生词本**, filter by video or search, then select a format and export the checked cards in the current results. All cards start checked. The folder button opens `flashcards` under your notebook.

- Import the **.apkg** file into Anki. The front shows the term. The back contains the definition, original dialogue, translation, source and available media. Select sentence audio, context audio or no audio. A note with a single recording uses that recording. Uncheck **剧照** to omit stills. Notes without media can still be exported.
- **TSV** has two tab-separated UTF-8 fields, front and back, without a header. Allow duplicate terms in the importer to keep separate examples.
- **PNG** and **JPG** produce one 1800 × 2250 image per card, including the still when available.

Cards stay in the original local Markdown note and are excluded from shared viewing. Corrections carry over when the selected term can still be uniquely identified. Otherwise the saved example and translation are preserved. Export again after editing.

## Playback and playlists

Use **Tab** or the top-right panel button to toggle the right sidebar. Drag its left edge or focus the divider and press the arrow keys to change its width. Double-click to restore automatic sizing. The available range is 292–720 pixels, limited by the window width. **音轨与字幕** and the bottom caption button both open track selection. The panel stays selected when you collapse the sidebar, enter and leave fullscreen or restart Clipplayer.

Use **F** to enter fullscreen. After about two seconds of inactivity the bottom controls hide, including while paused. Move the mouse to reveal them and press **Esc** to leave. Adjust this under **回放 → 全屏幕**. The caption button and the right-click menu let you switch tracks without leaving fullscreen. Black bars preserve the original aspect ratio.

The three buttons above **播放列表** switch between thumbnails, details and a compact list. The first two views update the current video's progress during playback and seeking. Right-click a file to restart playback, reorder or remove it, reveal the file or change the view.

![Light theme with the playlist in thumbnail view](./images/playlist.png)

Opening one video normally replaces the queue with videos in that folder, ordered by the numbers in their names. Subfolders are skipped. Disable this in the playlist or player settings to append only the selected video. Opening several videos appends them in selection order and starts the first. **添加视频** (Add videos) appends without interrupting playback.

Click an episode to switch to it, or click the current one to pause or resume. Removing entries or clearing the list leaves files and playback intact. By default, Clipplayer restores the local queue and pauses at the last position on launch. Completed videos restart from the beginning. If you removed the current item, the first remaining entry opens. Clearing the queue disables restoration until you add files. A video supplied on launch takes priority.

Playback normally advances to the next item and stops at the end. Automatic advance pauses during shared viewing. Manually changing videos ends the session.

Right-click the video or bottom bar on Windows for playback, looping, speed, tracks, subtitle timing and settings. **字幕时间** (Subtitle timing) shifts subtitles by 0.1, 0.5 or 1 second or resets the offset. The tracks panel allows repeated fine adjustments. Offsets affect your own display and revert to the configured default on file change. Picture subtitles can be displayed but do not supply text for the list.

Right-click a subtitle to copy it with or without its timestamp. A note's menu offers editing, replay, the card studio, favorites, export and recycling. Right-click the tracks panel to select streams or adjust timing. Right-click a chat message to copy it or jump to its time with your partner. Text inputs keep their standard editing menu.

## Keyboard shortcuts

| Default | Action |
| --- | --- |
| Ctrl+O / Ctrl+L | Open videos / load subtitles |
| Space / B | Play or pause / mark a line |
| Ctrl+← / Ctrl+→ | Previous / next episode |
| ← / → | Skip back / ahead five seconds |
| Comma / period | Previous / next frame |
| [ / ] | Previous / next subtitle |
| R / S | Toggle line loop / subtitle visibility |
| ↑ / ↓ / M | Volume up / down / mute |
| = / - | Faster / slower |
| F / Esc / Tab | Toggle fullscreen / leave fullscreen / toggle sidebar |
| Ctrl+, / Ctrl+Shift+S | Settings / screenshot |

Line navigation and looping require subtitle timing. Change keys under **播放器 → 按键** (Player → Keys). Click a binding, press the new combination and apply it. Alternatively, close the app before editing `config.toml` in the notebook.

## Settings

Click the gear at the bottom left, press **Ctrl+,** or right-click → **设置与快捷键**. Search or expand the groups on the left. Switching sections preserves pending changes. **应用** (Apply) saves without leaving. **确定** (OK) saves and returns to playback. **取消** (Cancel) discards changes since the last apply. **恢复本页默认值** resets only the current page and requires Apply. Recording and the local web remote start immediately.

- **播放器** (Player) controls restoration, autoplay, sidebar width and font size, theme, always-on-top, welcome screen, mouse and keyboard. File formats affect selection and folder scans without changing Windows associations.
- **回放** (Playback) includes skip and volume steps, aspect ratio, rotation, hardware decoding, HDR, fullscreen, shaders, synchronization and capture. Reopen the video where indicated. Actual hardware support depends on libmpv, the GPU and its driver.
- **字幕 → 默认样式** (Subtitles → Default style) controls fonts, positioning, margins, outlines, colors, opacity and libass. The preview is approximate. ASS styles may override settings. Try **强制使用默认样式** (Force default style). Picture subtitles cannot be restyled as text. Large margins, rotation or scaling can move text off screen.
- **播放器 → 用户界面** offers blue, green and amber palettes in light and dark modes. Use the sun or moon in the header to toggle modes. The sidebar and theme transitions follow the system's reduced motion preference.
- **内部滤镜** (Internal filters) covers decoding, audio language, channels, delay and devices. **扩展滤镜** (Additional filters) combines libmpv's FFmpeg effects including flip, sharpen, denoise, volume normalization, bass and treble. Video filters switch direct hardware decoding to copy-back mode.
- **调节** adjusts brightness, contrast, saturation, gamma and hue. **高级** covers buffers, dropped frames and actual output. **其它** shows version information. **笔记与学习** controls notebook location, index rebuilding, recycling, capture options, cards, speech recognition, OCR and translation.

![Subtitle color and opacity settings](./images/subtitles.png)

### Video output and hardware decoding

Choose the playback engine under **回放 → 输出**. Select **应用并重新打开当前影片** to reopen the current video paused at the same position. This ends a shared session. Check **当前输出** or **高级 → 当前播放信息** for the actual decoder.

| Mode | Requirements and behavior |
| --- | --- |
| libmpv | The default. Choose automatic detection, D3D11VA, NVIDIA NVDEC, a copy-back mode or software decoding. Unsupported formats or drivers may trigger software fallback. |
| DirectShow · LAV + EVR | Requires the registered 64-bit LAV Splitter Source, LAV Video and LAV Audio. EVR compatibility output reads frames back to system memory, which can cost more at high resolutions. |
| DirectShow · LAV + madVR | Also requires 64-bit madVR. For either DirectShow mode you can use the system LAV preferences or override decoding with D3D11, DXVA2 copy-back, NVIDIA CUVID or software decoding for the session. |

LAV, madVR and DirectVobSub are optional external components. In DirectShow mode, DirectVobSub handles on-screen and external subtitles. The sidebar can still read embedded text without it. Audio uses DirectSound and screenshots capture source frames. The libmpv picture controls, GLSL shaders, FFmpeg filters, audio device and subtitle style apply only to libmpv. Clipplayer attempts to fall back to libmpv if an external filter cannot start or its process exits.

### DVD, capture and local remote control

**回放 → DVD** opens an unencrypted VIDEO_TS folder or its parent. By default, the largest VTS title set by combined size is selected. You can choose a number instead. Segments are queued separately with independent clocks. Enable autoplay to play them in order. Disc menus, decryption and ISO mounting are unavailable.

**Ctrl+Shift+S** saves a frame under `screenshots`. **回放 → 采集** controls format and subtitle inclusion. On Windows, refresh DirectShow devices and choose a video input and optional audio input. Record 1–120 seconds to an MKV in `captures`, or stop early.

**播放器 → Web 界面** is off by default. Start it manually and open the temporary URL in a browser on the same PC. While the player page is active, control playback, volume, subtitles and fullscreen. It listens on 127.0.0.1 only. Stopping the service or quitting invalidates the URL.

## Watch together

1. Both people need the same release and their own copy of the same video. Try **播放示例** on both computers first. Names and locations may differ. Re-encoding or remuxing usually changes the fingerprint.
2. Open **一起看** (Watch together). Choose **局域网** (LAN) or **异地连接** (Remote). Click **创建共看** (Host) and privately share the complete invitation. It contains a temporary credential and address. The host waits up to 15 minutes.
3. The guest pastes the invitation and selects **加入共看** (Join). Clipplayer checks size and a fingerprint sampled at up to seven locations. Both players pause at the host’s position after connection.
4. Either person can play, pause, seek, change speed, step frames or loop. The host applies commands and sends progress after actions and every 400 ms. Line navigation and looping use the host’s subtitles. Volume, mute, subtitle visibility and fullscreen remain independent.
5. In **聊天** (Chat), Enter sends, Shift+Enter adds a line and Esc leaves the input. Clicking a message timestamp seeks for both people. The session keeps up to 500 messages in memory.

**Shared notes.** New marks are automatically shared during the session. Each machine generates its own screenshot and optional audio. Both people can edit the quote, translation, vocabulary, tags, review status and **共看笔记** (Shared note). For simultaneous conflicting submissions, the host version wins and a separate copy is tagged **共看冲突副本**. Copy any unsaved work you need before reloading a conflicting note.

Open **笔记本** (Notebook) and click **分享本条** (Share this note) to send an existing note for the current video. Personal notes, favorites, card settings, local paths and media files stay local. Saved notes remain on both PCs after disconnection. Edits then proceed independently. Sharing the same note in a new session gives the recipient a new copy.

LAN requires mutual reachability and uses no public relay. Remote mode uses iroh public relays for connection setup, preferring direct transport when available. Otherwise, the relay forwards encrypted traffic. The sidebar shows the connection type and round-trip time. Changing the video or notebook or choosing **退出** ends the session. After disconnection, host a new room and share a fresh invitation.

## Episode reports

Open **学习报告** and choose an episode. The playback time estimate excludes pauses and seeking. New words belong to the first episode where they were saved as cards. Older cards without a timestamp use the note creation date. Repeat encounters count distinct subtitle positions. Segments played at least twice appear as repeat listens. If a different video replaces a file at the same path, fingerprints keep the two reports separate. Viewing time starts with this version.

**回听本集收藏** plays saved clips in sequence. **开始复习** starts an exercise with fill-in-the-blank, translation or listening prompts. Reveal the answer and choose **再来一次** to try again or **记住了** to finish the item. This queue lasts for one practice session.

![Episode report and playback controls](./images/report.png)

## Storage and backups

The default notebook is `Clipplayer` under Documents. Under **设置 → 笔记与学习 → 笔记目录**, type the full path of an existing folder or click **浏览** and then **应用** or **确定**. This ends shared viewing and loads the target folder's preferences. Existing files stay in their original folder. To migrate, close the app, copy the whole notebook, then select the copy. Choose trusted folders because a notebook can specify external programs and network services. Setting `CLIPPLAYER_VAULT` before launch overrides the default location for that process.

If you edit the current notebook's settings at the same time, a successful switch saves those edits in the original folder. If the folder is missing or its configuration is invalid, check the message below the path field. Correct the problem and apply again, or click **取消** to discard the pending edits.

**新建笔记 → 保存到** controls new notes independently of the notebook folder. Choose the current notebook, a sidecar folder beside the video or a custom folder. Use **更改保存位置** to move a saved note and its media. A Markdown backup and existing assets stay in place.

Move the video and its `<filename>.clipplayer` folder together. Opening the movie discovers its notes. Drag a registered Markdown note into Clipplayer to return to its timestamp. Opening a moved file can repair a missing path when a single sampled fingerprint matches. Use **检查资源与重新关联** to check for missing video, audio, images and subtitles. Locate a single video or preview a batch of matches under a new directory. Check ambiguous matches and older notes without fingerprints manually. A different cut may change the timing.

- Back up the whole notebook, including `config.toml`, `learning.json`, `locations.json` and `shows/<title>/assets/`, plus external `.clipplayer` folders and the original videos. Saved stills and audio remain usable offline.
- `shows/<title>/*.md` contains YAML metadata and four sections named Quote, Translation, Vocab & Notes and Personal Note. Preserve IDs, section headings and relative asset paths in external editors.
- `.index/cache.db` is a rebuildable SQLite index. Startup scans the Markdown files. After external edits, refresh the notebook. Copy unsaved text before reloading a conflict.
- `exports/` holds exported Markdown files and ZIP bundles. Each ZIP includes available images, audio and the exported card. Check personal notes and local paths before sharing either format.
- `shows/<title>/.trash/` holds recycled Markdown. Assets remain in place. Restore from **回收站** in the notebook or settings. Clipplayer leaves conflicting files untouched. Leave shared viewing before recycling synchronized notes.
- `templates/` contains the notebook's custom card layouts.
- New settings are filled in when reading older configurations and written on save. Theme, queue, folder scan, autoplay and progress use local app storage. Moving the portable program folder alone does not move your notebook or playback history.

## Recognition and translation

With no text track, choose **本地识别并收藏** in the subtitle panel or **本地语音识别** after pressing **B**. These actions use the local Whisper model. If sentence translation is unconfigured, **翻译与解析** shows a shortcut to the service settings. Dictionary lookup and bilingual separation work offline.

Text subtitles are the first source. Otherwise type a line, click **语音转写** (Transcribe) or **识别字幕** (Recognize subtitles). OCR reads the bottom quarter by default. Use **框选区域** to draw a different region. Install the corresponding Windows OCR language. English is the default.

Automatic transcription and translation are off by default. Review results before exporting. Repeating recognition replaces the quote. Repeating analysis replaces the translation and vocabulary.

| Option | Data and setup |
| --- | --- |
| Local transcription | Both downloads bundle whisper.cpp and quantized Base.en. Leave the model path blank for the bundled model or specify your own CLI and GGML model. Audio stays on the PC. |
| Cloud transcription | Sends about eight seconds of mono WAV and the prompt to a compatible `/audio/transcriptions` endpoint. Set `CLIPPLAYER_ASR_KEY`. |
| Translation and phrases | Sends the quote to `/chat/completions`. For local Ollama use `http://localhost:11434/v1` with an installed model. Otherwise enter a versioned base URL and model, and set `CLIPPLAYER_AI_KEY` if needed. |

Remote endpoints require HTTPS. Restart the app after changing environment variables. Automatic speech and translation settings are independent.
