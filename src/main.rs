#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod directshow;
mod flashcards;
mod media;
mod menu;
mod player;
mod playlist;
mod preferences;
mod remote;
mod room;
mod sources;
mod vault;
use base64::{engine::general_purpose::STANDARD, Engine};
use player::Player;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use vault::{Config, Note, Vault};

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn exe_dir() -> PathBuf {
    env::current_exe().unwrap().parent().unwrap().to_owned()
}
fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    m.lock().map_err(|_| "内部状态不可用，请重新启动".into())
}
type Db = Arc<Mutex<Vault>>;
struct App {
    room: room::Room,
    player: Mutex<Player>,
    db: Mutex<Db>,
    location: PathBuf,
    surface: isize,
}
impl App {
    fn vault(&self) -> Result<Db> {
        Ok(lock(&self.db)?.clone())
    }
}
type Shared<'a> = State<'a, App>;

#[tauri::command]
fn position(window: WebviewWindow, state: Shared, r: [f64; 4], scale: f64, show: bool) {
    let surface = state.surface;
    let win = window.clone();
    let _ = window
        .run_on_main_thread(move || player::platform::position(&win, surface, r, scale, show));
}
#[tauri::command]
fn pin_window(window: WebviewWindow, on: bool) -> Result<()> {
    window.set_always_on_top(on).map_err(err)
}
#[tauri::command]
fn screen(window: WebviewWindow, full: bool) -> Result<()> {
    window.set_fullscreen(full).map_err(err)?;
    #[cfg(windows)]
    window_frame(&window, full);
    Ok(())
}
#[tauri::command]
fn info(state: Shared) -> Result<Value> {
    let db = state.vault()?;
    let v = lock(&db)?;
    let initial = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|x| x.is_file())
        .and_then(|x| std::path::absolute(x).ok());
    Ok(
        json!({"version":env!("CARGO_PKG_VERSION"),"templates":v.templates(),"defaults":&*preferences::DEFAULTS,"config":v.config,"root":v.root,"skipped":v.skipped,"sample":exe_dir().join("Dusk.mkv"),"initial":initial,"speech":exe_dir().join("speech/ggml-base.en-q5_1.bin").is_file()}),
    )
}
#[tauri::command]
async fn siblings(state: Shared<'_>, path: PathBuf) -> Result<Vec<PathBuf>> {
    let db = state.vault()?;
    let config = lock(&db)?.config.clone();
    scan_files(path, config).await
}
async fn scan_files(path: PathBuf, config: Config) -> Result<Vec<PathBuf>> {
    tauri::async_runtime::spawn_blocking(move || {
        let types = config.formats()?;
        let dir = path.parent().ok_or("找不到视频目录")?;
        let mut files = vec![path.clone()];
        for entry in fs::read_dir(dir).map_err(err)?.flatten() {
            let file = entry.path();
            let Some(ext) = file.extension().and_then(|s| s.to_str()) else {
                continue;
            };
            if types.iter().any(|v| ext.eq_ignore_ascii_case(v))
                && entry.file_type().is_ok_and(|t| t.is_file())
                && file != path
                && !(cfg!(windows) && file.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
            {
                files.push(file);
            }
        }
        Ok(files)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
async fn choose_videos(state: Shared<'_>) -> Result<Vec<String>> {
    let db = state.vault()?;
    let config = lock(&db)?.config.clone();
    Ok(rfd::AsyncFileDialog::new()
        .add_filter("视频", &config.formats()?)
        .add_filter("所有文件", &["*"])
        .pick_files()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|f| f.path().to_string_lossy().into_owned())
        .collect())
}
#[tauri::command]
async fn choose(kind: String) -> Result<Option<String>> {
    let picker = rfd::AsyncFileDialog::new();
    let file = match kind.as_str() {
        "sub" => {
            picker
                .add_filter("字幕", &["srt", "ass", "ssa", "vtt", "sup", "sub"])
                .pick_file()
                .await
        }
        "model" => picker.add_filter("Whisper", &["bin"]).pick_file().await,
        "shader" => picker.add_filter("GLSL", &["glsl"]).pick_file().await,
        "vault" | "dvd" => picker.pick_folder().await,
        _ => return Err("不支持的文件类型".into()),
    };
    Ok(file.map(|f| f.path().to_string_lossy().into_owned()))
}
#[tauri::command]
async fn switch_vault(
    app: AppHandle,
    state: Shared<'_>,
    path: PathBuf,
    config: Option<Config>,
) -> Result<()> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("请填写已存在的文件夹的完整路径，或点击「浏览」选择目录".into());
    }
    let db = state.vault()?;
    let root = lock(&db)?.root.clone();
    if path == root
        || fs::canonicalize(&root).is_ok_and(|p| fs::canonicalize(&path).is_ok_and(|q| p == q))
    {
        return match config {
            Some(c) => configure(state, c),
            None => Ok(()),
        };
    }
    let v = tauri::async_runtime::spawn_blocking(move || Vault::open(path))
        .await
        .map_err(err)?
        .map_err(|e| format!("无法打开目标笔记目录。{e}"))?;
    room::leave(&app, &state, "切换笔记本，共看已结束")?;
    let mut active = lock(&state.db)?;
    if !Arc::ptr_eq(&active, &db) {
        return Err("笔记目录已切换，请重新打开设置".into());
    }
    let current = lock(&db)?;
    let mut player = lock(&state.player)?;
    // An explicit vault override must not change the desktop user's default vault.
    let location = env::var_os("CLIPPLAYER_VAULT")
        .is_none()
        .then_some(state.location.as_path());
    apply_vault_change(&mut player, &current, &v, config, location)?;
    *active = Arc::new(Mutex::new(v));
    Ok(())
}

// Validate the destination before committing edits to the current notebook.
// A failed switch must leave the settings dialog free to retry or cancel.
fn apply_vault_change(
    player: &mut Player,
    current: &Vault,
    target: &Vault,
    mut edits: Option<Config>,
    location: Option<&std::path::Path>,
) -> Result<()> {
    let file = current.root.join("config.toml");
    let pending = if let Some(c) = &mut edits {
        c.complete();
        let data = toml::to_string_pretty(c).map_err(err)?;
        let original = fs::read(&file).map_err(err)?;
        player.apply_config(c, Some(&current.config))?;
        Some((data, original))
    } else {
        None
    };
    let previous = edits.as_ref().unwrap_or(&current.config);
    if let Err(e) = player.apply_config(&target.config, Some(previous)) {
        if edits.is_some() {
            let _ = player.apply_config(&current.config, Some(previous));
        }
        return Err(format!("目标笔记目录的播放设置无效。{e}"));
    }
    let commit = || -> Result<()> {
        if let Some((data, _)) = &pending {
            vault::write(&file, data.as_bytes())?;
        }
        if let Some(path) = location {
            if let Err(e) = vault::write(path, target.root.to_string_lossy().as_bytes()) {
                if let Some((_, original)) = &pending {
                    vault::write(&file, original)?;
                }
                return Err(e);
            }
        }
        Ok(())
    };
    commit().inspect_err(|_| {
        let _ = player.apply_config(&current.config, Some(&target.config));
    })
}
#[tauri::command]
fn set_rail_width(state: Shared, root: PathBuf, width: u32) -> Result<()> {
    if width != 0 && !(292..=720).contains(&width) {
        return Err("右栏宽度无效".into());
    }
    let db = state.vault()?;
    let mut v = lock(&db)?;
    if v.root != root {
        return Err("笔记目录已切换".into());
    }
    let mut c = v.config.clone();
    c.prefs.insert("railWidth".into(), json!(width));
    let data = toml::to_string_pretty(&c).map_err(err)?;
    vault::write(&v.root.join("config.toml"), data.as_bytes())?;
    v.config = c;
    Ok(())
}
#[tauri::command]
fn configure(state: Shared, mut config: Config) -> Result<()> {
    config.complete();
    let db = state.vault()?;
    let mut v = lock(&db)?;
    let data = toml::to_string_pretty(&config).map_err(err)?;
    let mut player = lock(&state.player)?;
    player.apply_config(&config, Some(&v.config))?;
    if let Err(error) = vault::write(&v.root.join("config.toml"), data.as_bytes()) {
        let _ = player.apply_config(&v.config, Some(&config));
        return Err(error);
    }
    v.config = config;
    Ok(())
}
#[tauri::command]
fn folder(state: Shared, flashcards: Option<bool>) -> Result<()> {
    let db = state.vault()?;
    let mut root = lock(&db)?.root.clone();
    if flashcards == Some(true) {
        root = flashcards::directory(&root)?;
    }
    #[cfg(windows)]
    let app = "explorer.exe";
    #[cfg(target_os = "macos")]
    let app = "open";
    media::program(app).arg(root).spawn().map_err(err)?;
    Ok(())
}
#[tauri::command]
async fn play(
    app: AppHandle,
    state: Shared<'_>,
    path: String,
    time: f64,
    paused: bool,
) -> Result<()> {
    room::leave(&app, &state, "切换影片，共看已结束")?;
    tauri::async_runtime::spawn_blocking(move || {
        lock(&app.state::<App>().player)?.load(&path, time, paused)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn control(state: Shared<'_>, op: String, value: String) -> Result<()> {
    room::handle(&state, &op, &value)
}
#[tauri::command]
async fn status(state: Shared<'_>) -> Result<Value> {
    Ok(lock(&state.player)?.status())
}

#[tauri::command]
async fn subtitles(state: Shared<'_>, path: String, sid: String) -> Result<Vec<media::Cue>> {
    // Copy the selection under the lock. Reading a whole file must not stall mpv.
    let (file, index) = {
        let p = lock(&state.player)?;
        if !p.loaded || p.path != path || p.prop("sid") != sid {
            return Err("字幕轨已变更".into());
        }
        let mut index = 0;
        let track = p
            .tracks
            .iter()
            .filter(|t| t["kind"] == "sub")
            .find(|t| {
                if t["id"] == sid {
                    return true;
                }
                if t["external"].as_str().unwrap_or_default().is_empty() {
                    index += 1;
                }
                false
            })
            .ok_or("未选择字幕轨")?;
        match track["external"].as_str() {
            Some(s) if !s.is_empty() => (s.to_owned(), 0),
            _ => (path, index),
        }
    };
    tauri::async_runtime::spawn_blocking(move || media::read_cues(&file, index))
        .await
        .map_err(err)?
}

fn prepare(app: AppHandle, db: Db, n: Note, c: Config, pending_text: bool) {
    let id = n.meta.id.clone();
    let notify = |msg: String| {
        let _ = app.emit("notice", msg);
    };
    let update = |note: &Note| {
        let _ = app.emit("changed", note);
    };
    let run = || -> Result<()> {
        let (frame, audio, rel) = {
            let v = lock(&db)?;
            let rel = format!("assets/{id}_clip.mp3");
            (v.asset(&id, &n.meta.frame_image)?, v.asset(&id, &rel)?, rel)
        };
        if let Err(e) = media::frame(&n, n.meta.timestamp_ms, &frame) {
            notify(format!("截图失败：{e}"))
        }
        let mut audio_ready = false;
        if c.capture_audio && !matches!(n.meta.audio_track.as_str(), "no" | "" | "auto") {
            match media::audio(&n, &audio) {
                Ok(()) => audio_ready = true,
                Err(e) => notify(format!("音频切片失败：{e}")),
            }
        }
        // A DirectShow note may precede subtitle loading. Recover the quote
        // from the original track and instant even if the user has since sought.
        let recovered = if pending_text && n.quote.is_empty() {
            media::captured_text(&n)
        } else {
            None
        };
        let mut fresh = {
            let v = lock(&db)?;
            let mut current = v.read(&id)?;
            let mut modified = audio_ready;
            if audio_ready {
                current.meta.audio_clip = rel;
            }
            if let Some(text) =
                recovered.filter(|_| current.quote.is_empty() && !current.meta.verified)
            {
                current.quote = text;
                current.meta.source_method = "soft_sub".into();
                modified = true;
            }
            if modified {
                v.save(current)?
            } else {
                current
            }
        };
        if pending_text && !fresh.quote.is_empty() {
            room::publish(&app, &fresh, false);
        }
        update(&fresh);
        if c.auto_asr && fresh.quote.is_empty() {
            let quote = media::asr(&c, &fresh)?;
            let v = lock(&db)?;
            let mut current = v.read(&id)?;
            if current.quote.is_empty() && !current.meta.verified {
                current.quote = quote;
                current.meta.source_method = "asr".into();
                fresh = v.save(current)?;
                drop(v);
                room::publish(&app, &fresh, false);
                update(&fresh)
            } else {
                return Ok(());
            }
        }
        if c.auto_ai
            && !fresh.quote.is_empty()
            && fresh.translation.is_empty()
            && fresh.vocab.is_empty()
        {
            let (t, vocab) = media::analyze(&c, &fresh.quote)?;
            let v = lock(&db)?;
            let mut current = v.read(&id)?;
            if current.quote == fresh.quote
                && current.translation.is_empty()
                && current.vocab.is_empty()
            {
                current.translation = t;
                current.vocab = vocab;
                let saved = v.save(current)?;
                drop(v);
                room::publish(&app, &saved, false);
                update(&saved)
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        // The note may have been recycled during background capture.
        if lock(&db).is_ok_and(|v| v.file(&id).is_ok()) {
            notify(e)
        }
    }
}
#[tauri::command]
async fn mark(app: AppHandle, state: Shared<'_>, cue: Option<vault::CueSelection>) -> Result<Note> {
    let db = state.vault()?;
    let config = lock(&db)?.config.clone();
    let (draft, pending_text) = {
        let player = lock(&state.player)?;
        #[cfg(windows)]
        let pending = if let Some(ds) = &player.directshow {
            ds.action("status", "")?;
            ds.state()["cuesPending"] == true
        } else {
            false
        };
        #[cfg(not(windows))]
        let pending = false;
        (Note::capture(&player, &config, cue)?, pending)
    };
    let n = lock(&db)?.save(draft)?;
    if config.pause_on_mark {
        room::handle(&state, "pause", "")?
    }
    room::publish(&app, &n, true);
    let copy = n.clone();
    tauri::async_runtime::spawn_blocking(move || prepare(app, db, copy, config, pending_text));
    Ok(n)
}
#[tauri::command]
async fn list(state: Shared<'_>, query: Value) -> Result<Vec<Note>> {
    let db = state.vault()?;
    let v = lock(&db)?;
    v.list(&query)
}
#[tauri::command]
async fn rebuild(state: Shared<'_>) -> Result<usize> {
    let db = state.vault()?;
    let mut v = lock(&db)?;
    v.rebuild()
}
#[tauri::command]
async fn save(app: AppHandle, state: Shared<'_>, note: Note) -> Result<Note> {
    let db = state.vault()?;
    let saved = lock(&db)?.edit(note)?;
    room::publish(&app, &saved, false);
    Ok(saved)
}
#[tauri::command]
async fn asset(state: Shared<'_>, id: String, kind: String) -> Result<String> {
    let db = state.vault()?;
    let (file, mime) = {
        let v = lock(&db)?;
        let n = v.read(&id)?;
        if kind == "audio" {
            (v.asset(&id, &n.meta.audio_clip)?, "audio/mpeg")
        } else {
            (v.asset(&id, &n.meta.frame_image)?, "image/jpeg")
        }
    };
    if !file.is_file() {
        return Ok(String::new());
    }
    let data = if kind == "thumb" {
        let mut data = std::io::Cursor::new(Vec::new());
        image::open(file)
            .map_err(err)?
            .thumbnail(230, 140)
            .write_to(&mut data, image::ImageFormat::Jpeg)
            .map_err(err)?;
        data.into_inner()
    } else {
        fs::read(file).map_err(err)?
    };
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(data)))
}
#[tauri::command]
async fn process(state: Shared<'_>, id: String, op: String, input: Value) -> Result<Value> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let (n, c, frame) = {
            let v = lock(&db)?;
            let n = v.read(&id)?;
            let path = v.asset(&id, &n.meta.frame_image)?;
            (n, v.config.clone(), path)
        };
        match op.as_str() {
            "frame" => {
                let ms = input.as_u64().ok_or("无效时间")?;
                media::frame(&n, ms, &frame)?;
                let v = lock(&db)?;
                let mut current = v.read(&id)?;
                current.meta.frame_ms = Some(ms);
                Ok(json!(v.save(current)?))
            }
            "prev" | "next" => Ok(json!(media::neighbor(&n, op == "prev")?)),
            "ocr" => Ok(json!(media::ocr(
                &c,
                &frame,
                serde_json::from_value(input).map_err(err)?
            )?)),
            "asr" => Ok(json!(media::asr(&c, &n)?)),
            "ai" => Ok(json!(media::analyze(&c, input.as_str().unwrap_or(""))?)),
            _ => Err("未知操作".to_owned()),
        }
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn export(state: Shared<'_>, id: String, png: String, copy: bool) -> Result<String> {
    let data = STANDARD.decode(png).map_err(err)?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("PNG 无效".into());
    }
    if copy {
        let img = image::load_from_memory(&data).map_err(err)?.to_rgba8();
        arboard::Clipboard::new()
            .map_err(err)?
            .set_image(arboard::ImageData {
                width: img.width() as usize,
                height: img.height() as usize,
                bytes: img.into_raw().into(),
            })
            .map_err(err)?;
        return Ok("已复制图片".into());
    }
    let db = state.vault()?;
    let path = lock(&db)?.asset(&id, &format!("assets/{id}_card.png"))?;
    vault::write(&path, &data)?;
    Ok(path.display().to_string())
}
#[cfg(windows)]
fn window_frame(win: &WebviewWindow, full: bool) {
    use windows_sys::Win32::Graphics::Dwm::*;
    if let Ok(hwnd) = win.hwnd() {
        let corners = if full {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        let border = if full {
            DWMWA_COLOR_NONE
        } else {
            DWMWA_COLOR_DEFAULT
        };
        // Windows 11 can keep a one-pixel DWM outline even on a borderless window.
        for (attribute, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, corners as u32),
            (DWMWA_BORDER_COLOR, border),
        ] {
            unsafe {
                DwmSetWindowAttribute(
                    hwnd.0,
                    attribute as u32,
                    std::ptr::from_ref(&value).cast(),
                    std::mem::size_of_val(&value) as u32,
                );
            }
        }
    }
}
fn setup(app: &mut tauri::App) -> Result<()> {
    let win = app.get_webview_window("main").unwrap();
    #[cfg(windows)]
    window_frame(&win, false);
    let config_dir = app.path().app_config_dir().map_err(err)?;
    fs::create_dir_all(&config_dir).map_err(err)?;
    let location = config_dir.join("vault.txt");
    let root = env::var_os("CLIPPLAYER_VAULT")
        .map(PathBuf::from)
        .or_else(|| fs::read_to_string(&location).ok().map(PathBuf::from))
        .unwrap_or(app.path().document_dir().map_err(err)?.join("Clipplayer"));
    let mut db = Vault::open(root)?;
    let mut player = Player::new(&win)?;
    if let Err(e) = player.apply_config(&db.config, None) {
        db.config.mpv = preferences::DEFAULTS.mpv.clone();
        db.config.prefs = preferences::DEFAULTS.prefs.clone();
        player.apply_config(&db.config, None)?;
        rfd::MessageDialog::new()
            .set_title("Clipplayer")
            .set_description(format!("{e}。本次启动使用默认播放设置，原配置文件未修改。"))
            .show();
    }
    app.manage(remote::Remote::default());
    app.manage(sources::Capture::default());
    app.on_menu_event(|handle, event| {
        if let Some(id) = event.id().as_ref().strip_prefix("player:") {
            let _ = handle.emit("player-action", id);
        }
    });
    app.manage(App {
        room: Mutex::new(None),
        surface: player.surface,
        player: Mutex::new(player),
        db: Mutex::new(Arc::new(Mutex::new(db))),
        location,
    });
    win.show().map_err(err)?;
    Ok(())
}
fn main() {
    #[cfg(windows)]
    if env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--directshow-worker")
    {
        directshow::worker();
        return;
    }
    tauri::Builder::default()
        .setup(|app| {
            if let Err(msg) = setup(app) {
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Error)
                    .set_title("Clipplayer 启动失败")
                    .set_description(&msg)
                    .show();
                return Err(msg.into());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            position,
            screen,
            info,
            choose,
            switch_vault,
            choose_videos,
            siblings,
            playlist::movie_preview,
            playlist::reveal_movie,
            set_rail_width,
            menu::popup,
            menu::copy_text,
            subtitles,
            configure,
            preferences::engine_info,
            preferences::font_names,
            sources::stop_capture,
            preferences::screenshot,
            sources::dvd_files,
            sources::capture_devices,
            sources::record_device,
            remote::remote,
            pin_window,
            folder,
            play,
            control,
            status,
            mark,
            list,
            rebuild,
            save,
            vault::library::trash_note,
            vault::library::deleted_notes,
            vault::library::restore_note,
            vault::library::export_note,
            vault::library::reveal_note,
            vault::templates::save_template,
            vault::templates::delete_template,
            asset,
            process,
            export,
            flashcards::export_deck,
            flashcards::export_image,
            room::room_start,
            room::room_leave,
            room::room_copy,
            room::room_chat,
            room::room_share
        ])
        .run(tauri::generate_context!())
        .expect("启动 Clipplayer");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires TEST_LIBMPV"]
    fn notebook_switch_validates_both_configs_before_saving() {
        let temp = tempfile::tempdir().unwrap();
        let original = Vault::open(temp.path().join("原目录")).unwrap();
        let mut target = Vault::open(temp.path().join("新目录")).unwrap();
        let file = original.root.join("config.toml");
        let initial = fs::read(&file).unwrap();
        let location = temp.path().join("vault.txt");
        let mut player = Player::create(0).unwrap();
        player.apply_config(&original.config, None).unwrap();
        let mut edits = original.config.clone();
        edits.mpv.insert("brightness".into(), json!(13));
        edits.prefs.insert("cueSize".into(), json!(21));
        target
            .config
            .prefs
            .insert("playbackEngine".into(), json!("invalid"));
        let switch = |player: &mut Player, target: &Vault, location: &std::path::Path| {
            apply_vault_change(
                player,
                &original,
                target,
                Some(edits.clone()),
                Some(location),
            )
        };
        assert!(switch(&mut player, &target, &location).is_err());
        assert_eq!(fs::read(&file).unwrap(), initial);
        assert_eq!(player.num("brightness"), 0.);
        assert!(!location.exists());
        target
            .config
            .prefs
            .insert("playbackEngine".into(), json!("mpv"));
        target.config.mpv.insert("brightness".into(), json!(-5));
        assert!(switch(&mut player, &target, &temp.path().join("missing/vault.txt")).is_err());
        assert_eq!(fs::read(&file).unwrap(), initial);
        assert_eq!(player.num("brightness"), 0.);
        switch(&mut player, &target, &location).unwrap();
        assert_eq!(player.num("brightness"), -5.);
        assert_eq!(
            fs::read_to_string(location).unwrap(),
            target.root.to_string_lossy()
        );
        let saved: Config = toml::from_str(&fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(saved.prefs["cueSize"], 21);
        assert_eq!(saved.mpv["brightness"], 13);
        assert_eq!(target.config.prefs["cueSize"], 14);
    }

    #[tokio::test]
    async fn sibling_scan_filters_files_and_keeps_selection_once() {
        let root = env::temp_dir().join(format!(
            "clipplayer-folder-{}",
            chrono::Local::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir_all(root.join("extras.mp4")).unwrap();
        let first = root.join("第1集.MKV");
        let second = root.join("第2集.mp4");
        for path in [
            &first,
            &second,
            &root.join("第1集.srt"),
            &root.join("extras.mp4/trailer.mp4"),
        ] {
            fs::write(path, []).unwrap();
        }
        let files = scan_files(second.clone(), preferences::DEFAULTS.clone())
            .await
            .unwrap();
        assert_eq!(files, vec![second, first]);
        fs::remove_dir_all(root).unwrap();
    }
}
