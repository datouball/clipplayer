# Clipplayer 0.5.0 user guide

[Home](../README.en.md) · [中文使用手册](./guide.md) · [Installation and troubleshooting](./release.md)

Use the top-left menu button to show or hide labels in the left navigation. Clipplayer remembers this choice and hides the navigation in fullscreen.

## From a line to a card

1. Open Clipplayer from Start or run `clipplayer.exe` in the extracted portable folder. Click **播放示例** (Play sample), drag in a video or press **Ctrl+O**. The track menu at the bottom right selects audio and subtitles. **Ctrl+L** loads an external subtitle file.
2. Press **B** on a line. Playback continues by default. A background task captures a frame and about eight seconds of MP3 audio, limited by the start and end of the video. In **字幕轨** (Subtitles), left-click a line to seek or right-click → **创建笔记** (Create note) to capture it at its adjusted start time without seeking. Turn off **跟随** (Follow) to scroll freely.
3. In **笔记** (Notes), open a note to join neighboring lines, replay audio, change the frame, translate the quote or explain a phrase. Moving the frame preserves the original mark time. Click a timestamp to return to the video. Changes save automatically. **Ctrl+S** saves immediately.
4. Click **制作卡片** (Make card). Choose a Polaroid, widescreen or magazine layout and a 1:1, 4:5, 3:4 or 16:9 aspect ratio. Select up to three vocabulary entries. Changing the quote here also updates the note.
5. **导出 PNG** writes an image under `assets`, replacing the previous export for that note. **复制图片** copies the image to the clipboard. The folder icon in the header opens the notebook.

## Vocabulary flashcards

Open a saved note, select *just in time* in *We made it just in time.* and click **选词制卡**. You can also select the text inside the dialog. Enter an optional definition or use the suggested one from a matching vocabulary line. Click **保存闪卡**. Repeat for another phrase in the same line. Click a saved term under the quote to edit or delete it.

Open **闪卡**, filter by video or search, then select a format and export the checked cards in the current results. All cards start checked. The folder button opens `flashcards` under your notebook.

- Import the **.apkg** file into Anki. The Clipplayer deck shows the term on the front. The back contains the definition, original dialogue with the term highlighted, translation, source and timestamp. Uncheck **附带剧照** to omit stills. The same term in different notes creates separate cards.
- **TSV** has two tab-separated UTF-8 fields, front and back, without a header. Allow duplicate terms in the importer to keep separate examples.
- **PNG** and **JPG** produce one 1800 × 2250 image per card, including the still when available.

Cards stay in the original local Markdown note and are excluded from shared viewing. Corrections carry over when the selected term can still be uniquely identified. Otherwise the saved example and translation are preserved. Export again after editing.

## Playback and playlists

**Tab** shows or hides the right sidebar with subtitles, playlist (**播放列表**), notes and chat (**聊天**). Hiding it during playback can also hide the header. The playlist button at the bottom brings the list back.

Opening one video normally replaces the queue with videos in that folder, ordered by the numbers in their names. Subfolders are skipped. Disable this in the playlist or player settings to append only the selected video. Opening several videos appends them in selection order and starts the first. **添加视频** (Add videos) appends without interrupting playback.

Click an episode to switch to it, or click the current one to pause or resume. Removing entries or clearing the list leaves files and playback intact. By default, Clipplayer restores the local queue and pauses at the last position on launch. Completed videos restart from the beginning. If you removed the current item, the first remaining entry opens. Clearing the queue disables restoration until you add files. A video supplied on launch takes priority.

Playback normally advances to the next item and stops at the end. Automatic advance pauses during shared viewing. Manually changing videos ends the session.

Right-click the video or bottom bar on Windows for playback, looping, speed, tracks, subtitle timing and settings. **字幕时间** (Subtitle timing) shifts subtitles by 0.1, 0.5 or 1 second or resets the offset. The tracks panel allows repeated fine adjustments. Offsets affect your own display and revert to the configured default on file change. Picture subtitles can be displayed but do not supply text for the list.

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

Click the gear at the bottom left, press **Ctrl+,** or right-click → **设置与快捷键**. Search or expand the groups on the left. Switching sections preserves pending changes. **应用** (Apply) saves without leaving. **确定** (OK) saves and returns to playback. **取消** (Cancel) discards changes since the last apply. **恢复本页默认值** resets only the current page and requires Apply. Actions such as recording, opening files and changing notebooks take effect immediately.

- **播放器** (Player) controls restoration, autoplay, sidebar width and font size, theme, always-on-top, welcome screen, mouse and keyboard. File formats affect selection and folder scans without changing Windows associations.
- **回放** (Playback) includes skip and volume steps, aspect ratio, rotation, hardware decoding, HDR, fullscreen, shaders, synchronization and capture. Reopen the video where indicated. Actual hardware support depends on libmpv, the GPU and its driver.
- **字幕 → 默认样式** (Subtitles → Default style) controls fonts, positioning, margins, outlines, colors, opacity and libass. The preview is approximate. ASS styles may override settings. Try **强制使用默认样式** (Force default style). Picture subtitles cannot be restyled as text. Large margins, rotation or scaling can move text off screen.
- **内部滤镜** (Internal filters) covers decoding, audio language, channels, delay and devices. **扩展滤镜** (Additional filters) combines built-in FFmpeg effects including flip, sharpen, denoise, volume normalization, bass and treble. Video filters switch direct hardware decoding to copy-back mode. DirectShow plug-ins are not loaded here.
- **调节** adjusts brightness, contrast, saturation, gamma and hue. **高级** covers buffers, dropped frames and actual output. **其它** includes notebook selection, index rebuilding and version information. **笔记与学习** controls marking, audio, cards, speech recognition, OCR and translation.

![Subtitle color and opacity settings](./images/subtitles.png)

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

## Storage and backups

The default notebook is `Clipplayer` under Documents. Select another trusted folder in settings, or set `CLIPPLAYER_VAULT` before launching to override the location. A notebook can specify external programs and network services. Switching folders does not move files.

- Back up the whole notebook, including `config.toml` and `shows/<title>/assets/` with JPG, MP3 and PNG files. Keep the videos separately. Correct `media_path` if a video moves so seeking and recapture work.
- `shows/<title>/*.md` contains YAML metadata and four sections named Quote, Translation, Vocab & Notes and Personal Note. Preserve IDs, section headings and relative asset paths in external editors.
- `.index/cache.db` is a rebuildable SQLite index. Startup scans the Markdown files. After external edits, refresh the notebook. Copy unsaved text before reloading a conflict.
- New settings are filled in when reading older configurations and written on save. Theme, queue, folder scan, autoplay and progress use local app storage. Moving the portable program folder alone does not move your notebook or playback history.

## Recognition and translation

Text subtitles are the first source. Otherwise type a line, click **语音转写** (Transcribe) or **识别字幕** (Recognize subtitles). OCR reads the bottom quarter by default. Use **框选区域** to draw a different region. Install the corresponding Windows OCR language. English is the default.

Automatic transcription and translation are off by default. Review results before exporting. Repeating recognition replaces the quote. Repeating analysis replaces the translation and vocabulary.

| Option | Data and setup |
| --- | --- |
| Local transcription | Both downloads bundle whisper.cpp and quantized Base.en. Leave the model path blank for the bundled model or specify your own CLI and GGML model. Audio stays on the PC. |
| Cloud transcription | Sends about eight seconds of mono WAV and the prompt to a compatible `/audio/transcriptions` endpoint. Set `CLIPPLAYER_ASR_KEY`. |
| Translation and phrases | Sends the quote to `/chat/completions`. For local Ollama use `http://localhost:11434/v1` with an installed model. Otherwise enter a versioned base URL and model, and set `CLIPPLAYER_AI_KEY` if needed. |

Remote endpoints require HTTPS. Restart the app after changing environment variables. Automatic speech and translation settings are independent.
