# 构建与测试 / Build and test

播放器采用 Rust、Tauri 2、原生 libmpv 子窗口和本地 HTML/CSS/JavaScript。Windows 还可选择本机的 DirectShow 组件。FFmpeg 在后台完成精确寻址截帧、音频切片及相邻字幕提取。设计记录见 [DESIGN.md](../DESIGN.md)。

Windows 构建需要 Rust MSVC 工具链、Visual Studio C++ 构建工具、Windows SDK、PowerShell 7、支持 7z 的 tar、curl 和 PATH 中可用的 FFmpeg。前端资源已经随源代码提供，无需安装 Node 依赖。

```powershell
# 含本地英文语音识别组件
pwsh -File .\scripts\build.ps1 -WithSpeech
# 启动打包后的程序
.\dist\Clipplayer\clipplayer.exe
```

构建脚本会下载并校验固定版本的 libmpv，指定 `-WithSpeech` 时还会下载并校验 Whisper CLI 与模型。已有缓存时复用。脚本不会移除上次构建留下的可选组件。若只需基础版，可移走便携目录中的 `speech` 子目录。

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
# 包括真实 FFmpeg、系统 OCR 和本地转写测试
$env:TEST_WHISPER_CLI = "$PWD\dist\Clipplayer\speech\whisper-cli.exe"
$env:TEST_WHISPER_MODEL = "$PWD\dist\Clipplayer\speech\ggml-base.en-q5_1.bin"
$env:TEST_LIBMPV = "$PWD\dist\Clipplayer\libmpv-2.dll"
# 可选。设置后测试会联系 iroh 公共中继，仅使用合成测试数据
$env:TEST_DUET_RELAY = "1"
cargo test -- --include-ignored
```

### Windows 界面回归测试 / Windows UI tests

在可见的 Windows 桌面运行。脚本会打开两次播放器，使用临时笔记目录和独立的 WebView2 用户数据目录。测试期间请让播放器保持在前台，以便核对视频边缘的实际像素。测试会覆盖原生菜单、播放列表进度、全屏选轨与自动隐藏、拖动右栏和卡片图层、笔记导出和恢复、目录切换失败与重试、重启后的设置和播放进度。

```powershell
python -m venv .tools/ui-test
.\.tools\ui-test\Scripts\python.exe -m pip install playwright pillow
.\.tools\ui-test\Scripts\python.exe scripts/test-windows-ui.py .\dist\Clipplayer\clipplayer.exe
# 含语音模型的版本可验证字幕学习、Anki 媒体、学习报告和跨目录迁移
.\.tools\ui-test\Scripts\python.exe scripts/test-learning-ui.py .\dist\Clipplayer\clipplayer.exe
# 本机已注册 64 位 LAV、madVR 和 DirectVobSub 时，还可以执行
.\.tools\ui-test\Scripts\python.exe scripts/test-windows-ui.py .\dist\Clipplayer\clipplayer.exe --directshow
```

Use an extracted build with its bundled sample and playback libraries. The script launches Clipplayer twice in a temporary notebook and WebView2 profile. Keep its window unobstructed so the screenshot checks can read the video and all four screen edges. The optional `--directshow` checks require installed 64-bit LAV Filters, madVR and DirectVobSub. The test uses WebView2 directly and needs no Playwright browser download.

当前交付针对 Windows x64。macOS 的 NSView 嵌入代码尚未在 Mac 上构建、运行或打包，预期依赖 libmpv、FFmpeg 和 Tesseract。默认内核的解码选项见 [mpv 硬件解码文档](https://mpv.io/manual/master/#options-hwdec)。

Windows 的 DirectShow 模式由同一个可执行文件启动独立进程，播放控制经标准输入输出传递。主进程负责播放器界面和笔记，子进程按用户选择连接已注册的 64 位 [LAV Filters](https://github.com/Nevcairiel/LAVFilters)、系统 EVR 或 [madVR](https://www.madvr.com/)，可选 DirectVobSub。外部组件不参与打包。EVR 使用分层子窗口，`windows.manifest` 保留 Common Controls 并声明兼容的 Windows 版本。[EVR 显示接口](https://learn.microsoft.com/en-us/windows/win32/medfound/using-the-video-display-controls)和 [LAV 解码器状态接口](https://github.com/Nevcairiel/LAVFilters/blob/master/include/LAVVideoSettings.h)供开发时查阅。

## 第三方组件

离线查词使用 [ECDICT](https://github.com/skywind3000/ECDICT/tree/39cfb9672c0906b63569e0453c2e6abfb9ab182a) 的常用词、词形和多词表达，另补充了部分口语释义。[MIT 许可文本](../notices/ECDICT.txt) 随程序分发。`data/english.tsv.gz` 已随源码提供，构建时直接嵌入程序。若需重建词表，下载上述提交的 `ecdict.csv`，运行 `python scripts/build-dictionary.py <CSV路径>`。脚本校验原文件的 SHA-256 后生成压缩词表。

The offline dictionary is compiled into the executable. It uses a filtered snapshot of ECDICT and a small set of conversational glosses. The pinned source URL and checksum are in [build-dictionary.py](../scripts/build-dictionary.py). See the [license notice](../notices/ECDICT.txt).

Windows 安装版和便携版目录中的 `notices` 存放外部组件的许可文本。播放器动态加载 [mpv](https://github.com/mpv-player/mpv) 的 [Windows LGPL 构建](https://github.com/zhongfly/mpv-winbuild)，另行启动 [FFmpeg](https://ffmpeg.org/) 和可选的 [whisper.cpp](https://github.com/ggml-org/whisper.cpp)。英文模型使用 [Whisper 的 GGML 量化文件](https://huggingface.co/ggerganov/whisper.cpp)。界面图标来自 [Lucide](https://lucide.dev/)。示例视频包含 AI 生成的蓝色海岸插画、系统语音朗读和内封英文字幕。点击「播放示例」时会配对加载 `sample/Dusk.zh.srt`。

## 发布包 / Distribution packages

在项目根目录用 PowerShell 7 运行以下命令。脚本会校验并解压固定版本的 FFmpeg 和 NSIS，无需全局安装这两项工具。两份发行包使用同一份干净的文件目录。输出位于 `dist/<版本号>/`，构建暂存目录位于 `.tools/stage-*/`。

```powershell
pwsh -NoProfile -File .\scripts\package.ps1
```

## English

Clipplayer uses Rust, Tauri 2, a native libmpv child window and a bundled HTML/CSS/JavaScript interface. FFmpeg extracts frames, audio and nearby subtitle cues. The Windows x64 build requires Rust MSVC, Visual Studio C++ Build Tools, the Windows SDK, PowerShell 7, curl and a tar executable that supports 7z. No Node installation is needed. The macOS embedding code has not been built or tested on a Mac.

- **Build both packages** with the command above from the repository root. The script checks SHA-256 hashes of downloaded dependencies and stages both editions from a clean directory. Find the per-user NSIS installer, portable ZIP and SHA256SUMS.txt under `dist/<version>/`. Temporary build folders remain under `.tools/stage-*/`.
- **Build a development copy** with the first command block on this page. Put a standalone FFmpeg executable on PATH. Omit `-WithSpeech` for a smaller build in a fresh directory. The build reuses verified downloads and leaves existing optional files in place.
- **Test** with the second command block. The extended suite uses FFmpeg, English Windows OCR, libmpv and local speech recognition. Set `TEST_DUET_RELAY=1` only to include a public relay test with synthetic data. It does not simulate watching between two distant PCs.

## 组件来源 / Component sources

Both distributions include license notices in `notices/`. The player loads libmpv dynamically and invokes FFmpeg and whisper.cpp as separate programs. The sample uses AI-generated coastal artwork, synthesized speech and embedded English subtitles.

| Component | Source and build |
| --- | --- |
| libmpv | [mpv 55de5f1627](https://github.com/mpv-player/mpv/tree/55de5f1627c4a1b308fb08d420a34d09798a34ec) · [Windows LGPL build](https://github.com/zhongfly/mpv-winbuild/releases/tag/2026-12-13-55de5f1627) |
| FFmpeg | [7.1 source](https://ffmpeg.org/releases/ffmpeg-7.1.tar.xz) · [Gyan 7.1 Essentials](https://github.com/GyanD/codexffmpeg/releases/tag/7.1) · `ffmpeg -buildconf` |
| Speech | [whisper.cpp v1.9.2](https://github.com/ggml-org/whisper.cpp/tree/v1.9.2) · [Base.en Q5_1 model](https://huggingface.co/ggerganov/whisper.cpp) |
| Icons | [Lucide](https://lucide.dev/) |
| Installer | [NSIS 3.13](https://github.com/tauri-apps/binary-releases/releases/tag/nsis-3.13) |
