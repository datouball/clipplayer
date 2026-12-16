#[cfg(windows)]
use crate::directshow::{self, Launch, Session};
use crate::{exe_dir, Result};
use libloading::Library;
use serde_json::{json, Value};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::Path,
    ptr,
};
use tauri::WebviewWindow;

type Handle = *mut c_void;
type Set = unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> i32;
#[repr(C)]
struct Event {
    id: i32,
    error: i32,
    user: u64,
    data: Handle,
}

pub struct Player {
    ctx: Handle,
    get: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(Handle),
    set: Set,
    command: unsafe extern "C" fn(Handle, *const *const c_char) -> i32,
    wait: unsafe extern "C" fn(Handle, f64) -> *const Event,
    destroy: unsafe extern "C" fn(Handle),
    _lib: Library,
    pub surface: isize,
    pub path: String,
    pub loaded: bool,
    pub sub_delay: f64,
    pub failure: String,
    pub tracks: Vec<Value>,
    pub notice: String,
    pub study: crate::subtitles::Study,
    #[cfg(windows)]
    pub directshow: Option<Session>,
    #[cfg(windows)]
    pub output: directshow::Output,
}
// All client API access is serialized by the app mutex. Native view geometry
// is changed only on the window thread.
unsafe impl Send for Player {}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.ctx) }
    }
}

fn string(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}
impl Player {
    pub fn new(window: &WebviewWindow) -> Result<Self> {
        Self::create(platform::create(window)?)
    }
    pub(crate) fn create(surface: isize) -> Result<Self> {
        #[cfg(windows)]
        let files = [exe_dir().join("libmpv-2.dll")];
        #[cfg(target_os = "macos")]
        let files = [
            exe_dir().join("libmpv.dylib"),
            "/opt/homebrew/lib/libmpv.dylib".into(),
            "/usr/local/lib/libmpv.dylib".into(),
        ];
        #[cfg(test)]
        let files = [std::env::var_os("TEST_LIBMPV")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| files[0].clone())];
        unsafe {
            let lib = files
                .iter()
                .find_map(|p| Library::new(p).ok())
                .ok_or("无法加载 libmpv，请检查程序目录中的播放库")?;
            macro_rules! sym {
                ($name:literal) => {
                    *lib.get(concat!("mpv_", $name).as_bytes())
                        .map_err(|e| e.to_string())?
                };
            }
            let create: unsafe extern "C" fn() -> Handle = sym!("create");
            let init: unsafe extern "C" fn(Handle) -> i32 = sym!("initialize");
            let option: Set = sym!("set_option_string");
            let ctx = create();
            if ctx.is_null() {
                return Err("mpv_create 失败".into());
            }
            let player = Self {
                ctx,
                get: sym!("get_property_string"),
                free: sym!("free"),
                set: sym!("set_property_string"),
                command: sym!("command"),
                wait: sym!("wait_event"),
                destroy: sym!("terminate_destroy"),
                _lib: lib,
                surface,
                path: String::new(),
                failure: String::new(),
                loaded: false,
                sub_delay: 0.,
                tracks: vec![],
                notice: String::new(),
                study: Default::default(),
                #[cfg(windows)]
                directshow: None,
                #[cfg(windows)]
                output: Default::default(),
            };
            for (k, v) in [
                ("config", "no"),
                ("terminal", "no"),
                ("idle", "yes"),
                ("keep-open", "yes"),
                ("osc", "no"),
                ("input-default-bindings", "no"),
                ("input-vo-keyboard", "no"),
                ("input-cursor", "no"),
                ("osd-level", "0"),
                ("hwdec", "auto-safe"),
                ("vo", if surface == 0 { "null" } else { "gpu-next,gpu" }),
                ("audio", if surface == 0 { "no" } else { "auto" }),
                ("tone-mapping", "auto"),
                ("sub-auto", "fuzzy"),
                ("slang", "eng,en,zh"),
                ("alang", "eng,en"),
                ("sub-font-size", "42"),
                ("sub-margin-y", "38"),
                ("sub-border-size", "2"),
                ("screenshot-format", "jpg"),
                ("wid", &surface.to_string()),
            ] {
                if option(ctx, string(k).as_ptr(), string(v).as_ptr()) < 0 && k == "wid" {
                    return Err("无法嵌入播放窗口".into());
                }
            }
            if init(ctx) < 0 {
                return Err("libmpv 初始化失败".into());
            }
            Ok(player)
        }
    }
    pub fn prop(&self, k: &str) -> String {
        #[cfg(windows)]
        if let Some(value) = self.directshow.as_ref().and_then(|ds| ds.prop(k)) {
            return value;
        }
        let value = self.mpv_prop(k);
        if k == "sid" {
            self.original_sid(value)
        } else {
            value
        }
    }
    pub fn mpv_prop(&self, k: &str) -> String {
        unsafe {
            let p = (self.get)(self.ctx, string(k).as_ptr());
            if p.is_null() {
                return String::new();
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.free)(p.cast());
            s
        }
    }
    pub fn num(&self, k: &str) -> f64 {
        self.prop(k).parse().unwrap_or(0.)
    }
    pub fn put(&self, k: &str, v: &str) -> Result<()> {
        #[cfg(windows)]
        if let Some(ds) = &self.directshow {
            if matches!(k, "pause" | "speed" | "ab-loop-a" | "ab-loop-b") {
                return ds.action(k, v);
            }
        }
        if unsafe { (self.set)(self.ctx, string(k).as_ptr(), string(v).as_ptr()) } < 0 {
            return Err(format!("无法设置 {k}"));
        }
        Ok(())
    }
    pub fn cmd(&self, args: &[&str]) -> Result<()> {
        #[cfg(windows)]
        if let Some(ds) = &self.directshow {
            if let ["seek", time, "absolute+exact"] = args {
                return ds.action("sync-seek", time);
            }
        }
        let strings: Vec<_> = args.iter().map(|a| string(a)).collect();
        let mut argv: Vec<_> = strings.iter().map(|s| s.as_ptr()).collect();
        argv.push(ptr::null());
        let code = unsafe { (self.command)(self.ctx, argv.as_ptr()) };
        if code < 0 {
            return Err(format!("{} 执行失败 ({code})", args[0]));
        }
        Ok(())
    }
    fn update_tracks(&mut self) {
        self.tracks=(0..self.num("track-list/count") as i32).map(|i|{
            let read=|name:&str|self.prop(&format!("track-list/{i}/{name}"));
            json!({"id":read("id"),"kind":read("type"),"title":read("title"),"lang":read("lang"),"codec":read("codec"),"external":read("external-filename")})
        }).filter(|t| t["kind"]!="sub" || !self.is_study_track(t["id"].as_str().unwrap_or_default())).collect()
    }
    pub fn status(&mut self) -> Value {
        #[cfg(windows)]
        if let Some(ds) = &self.directshow {
            match ds.action("status", "") {
                Ok(()) => {
                    let mut data = ds.state();
                    data["notice"] = json!(self.notice);
                    return data;
                }
                Err(e) => {
                    let time = self.num("time-pos");
                    let paused = self.prop("pause") == "yes";
                    self.close_directshow();
                    self.notice = format!("外部滤镜已停止，切回 libmpv。{e}");
                    if let Err(e) = self.load_mpv(&self.path.clone(), time, paused) {
                        self.failure = e;
                        self.loaded = false;
                    }
                }
            }
        }
        loop {
            let event = unsafe { &*(self.wait)(self.ctx, 0.) };
            match event.id {
                0 => break,
                8 => {
                    self.loaded = true;
                    self.failure.clear();
                    self.update_tracks()
                }
                7 if !event.data.is_null() && unsafe { *event.data.cast::<i32>() } == 4 => {
                    self.failure = "无法播放此文件，请检查文件内容与解码支持".into();
                    self.loaded = false
                }
                18 | 19 => self.update_tracks(),
                _ => {}
            }
        }
        json!({
            "path":self.path, "loaded":self.loaded, "error":self.failure,"notice":self.notice,
            "time":self.num("time-pos"), "duration":self.num("duration"),
            "pause":self.prop("pause")=="yes", "eof":self.prop("eof-reached")=="yes",
            "speed":self.num("speed"), "volume":self.num("volume"), "mute":self.prop("mute")=="yes",
            "sub":self.prop("sub-text"), "sid":self.prop("sid"), "aid":self.prop("aid"),
            "delay":self.num("sub-delay"), "visible":self.prop("sub-visibility")=="yes",
            "tracks":self.tracks, "looped":self.prop("ab-loop-b").parse::<f64>().is_ok()
        })
    }
    pub fn load(&mut self, path: &str, time: f64, paused: bool) -> Result<()> {
        if !Path::new(path).is_file() || !Path::new(path).is_absolute() {
            return Err("找不到视频文件".into());
        }
        self.notice.clear();
        self.reset_study();
        #[cfg(windows)]
        {
            self.close_directshow();
            if self.output.engine != "mpv" && self.surface != 0 {
                // Release the native video surface before handing it to a renderer.
                self.cmd(&["stop"])?;
                let use_subs = self.output.vobsub && directshow::has_subtitles();
                let opts = Launch {
                    host: self.surface,
                    parent: std::process::id(),
                    path: path.into(),
                    madvr: self.output.engine == "madvr",
                    hardware: self.output.hardware.clone(),
                    vobsub: use_subs,
                    visible: self.prop("sub-visibility") == "yes",
                    audio_languages: self.mpv_prop("alang"),
                    subtitle_languages: self.mpv_prop("slang"),
                    delay: self.sub_delay,
                    volume: self.num("volume").clamp(0., 100.),
                    mute: self.prop("mute") == "yes",
                    speed: self.num("speed").clamp(0.25, 4.),
                    time: time.max(0.),
                    paused,
                };
                match Session::open(&opts) {
                    Ok(ds) => {
                        self.tracks = ds.state()["tracks"].as_array().cloned().unwrap_or_default();
                        self.directshow = Some(ds);
                        self.path = path.into();
                        self.loaded = true;
                        self.failure.clear();
                        if !use_subs && self.tracks.iter().any(|t| t["kind"] == "sub") {
                            self.notice = "未启用 DirectVobSub，文字字幕仅在右栏显示".into();
                        }
                        return Ok(());
                    }
                    Err(e) => self.notice = format!("外部滤镜不可用，已改用 libmpv。{e}"),
                }
            }
        }
        self.load_mpv(path, time, paused)
    }
    #[cfg(windows)]
    fn close_directshow(&mut self) {
        if let Some(ds) = self.directshow.take() {
            for key in ["volume", "mute", "speed"] {
                if let Some(value) = ds.prop(key) {
                    let _ = self.put(key, &value);
                }
            }
        }
    }
    fn load_mpv(&mut self, path: &str, time: f64, paused: bool) -> Result<()> {
        self.status();
        self.clear_loop()?;
        self.put("sub-delay", &self.sub_delay.to_string())?;
        self.put("pause", if paused { "yes" } else { "no" })?;
        self.cmd(&[
            "loadfile",
            path,
            "replace",
            "-1",
            &format!("start={}", time.max(0.)),
        ])?;
        self.loaded = false;
        self.path = path.into();
        self.failure.clear();
        self.tracks.clear();
        Ok(())
    }
    pub fn clear_loop(&self) -> Result<()> {
        self.put("ab-loop-b", "no")?;
        self.put("ab-loop-a", "no")
    }
    pub fn action(&mut self, op: &str, value: &str) -> Result<()> {
        // Selecting the main track again should reveal it without discarding
        // the paired timeline. The UI reloads cues only if the ID changes.
        if op == "sid"
            && self.study.sid == value
            && !self.study.lines.is_empty()
            && self.prop("sid") == value
        {
            if self.prop("sub-visibility") != "yes" {
                return self.action("sub", "");
            }
            return Ok(());
        }
        if matches!(op, "subtitle" | "sid") {
            self.reset_study()
        }
        #[cfg(windows)]
        if let Some(ds) = &self.directshow {
            ds.action(op, value)?;
            if op == "subtitle" {
                self.tracks = ds.state()["tracks"].as_array().cloned().unwrap_or_default();
            }
            return Ok(());
        }
        let val = || {
            value
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or("无效数字")
        };
        match op {
            "toggle" => {
                if self.prop("eof-reached") == "yes" {
                    self.cmd(&["seek", "0", "absolute+exact"])?;
                    self.put("pause", "no")
                } else {
                    self.cmd(&["cycle", "pause"])
                }
            }
            "back" => self.cmd(&["frame-back-step"]),
            "forward" => self.cmd(&["frame-step"]),
            "mute" => self.cmd(&["cycle", "mute"]),
            "sub" => self.cmd(&["cycle", "sub-visibility"]),
            "seek" | "skip" => {
                self.clear_loop()?;
                self.cmd(&[
                    "seek",
                    &val()?.to_string(),
                    if op == "seek" {
                        "absolute+exact"
                    } else {
                        "relative+exact"
                    },
                ])
            }
            "volume" => {
                self.put("mute", "no")?;
                self.put(op, &val()?.clamp(0., 100.).to_string())
            }
            "speed" => self.put(op, &val()?.clamp(0.25, 4.).to_string()),
            "delay" => self.put("sub-delay", &val()?.clamp(-600., 600.).to_string()),
            "aid" | "sid" => {
                self.put(op, value)?;
                if op == "sid" {
                    self.put("sub-visibility", "yes")?
                }
                Ok(())
            }
            "subtitle" if Path::new(value).is_file() => {
                self.cmd(&["sub-add", value, "select"])?;
                self.update_tracks();
                self.put("sub-visibility", "yes")
            }
            "previous" | "next" => {
                self.clear_loop()?;
                self.cmd(&["sub-seek", if op == "previous" { "-1" } else { "1" }])
            }
            "repeat" => {
                if self.num("ab-loop-b") > 0. {
                    return self.clear_loop();
                }
                let a = self.num("sub-start");
                let b = self.num("sub-end");
                if b <= a {
                    return Err("请在有文本字幕的台词处开启复读".into());
                }
                let offset = self.num("sub-delay");
                let a = (a + offset).max(0.).to_string();
                self.put("ab-loop-a", &a)?;
                self.put("ab-loop-b", &(b + offset).to_string())?;
                self.cmd(&["seek", &a, "absolute+exact"])?;
                self.put("pause", "no")
            }
            _ => Err("此操作不可用".into()),
        }
    }
}

#[cfg(windows)]
pub mod platform {
    use super::*;
    use tauri::Emitter;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    };

    // The disabled mpv host sends mouse input to its parent instead of WebView2.
    unsafe extern "system" fn video_mouse(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        let window = data as *mut WebviewWindow;
        if msg == WM_MOUSEMOVE {
            // Windows can resend WM_MOUSEMOVE after a layout change even if the
            // pointer is stationary. Only real motion should reset the idle timer.
            thread_local! {
                static LAST_MOVE: std::cell::Cell<Option<(usize, LPARAM, std::time::Instant)>> =
                    const { std::cell::Cell::new(None) };
            }
            let skip = LAST_MOVE.with(|last| {
                if last.get().is_some_and(|(window, position, t)| {
                    window == hwnd as usize && (position == lp || t.elapsed().as_millis() < 50)
                }) {
                    return true;
                }
                last.set(Some((hwnd as usize, lp, std::time::Instant::now())));
                false
            });
            if skip {
                return DefSubclassProc(hwnd, msg, wp, lp);
            }
        }
        if matches!(
            msg,
            WM_RBUTTONUP | WM_LBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_MOUSEMOVE
        ) && IsWindowVisible(id as HWND) != 0
        {
            let mut rect = std::mem::zeroed();
            let mut point = windows_sys::Win32::Foundation::POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            if GetWindowRect(id as HWND, &mut rect) != 0
                && (msg == WM_MOUSEWHEEL
                    || windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut point) != 0)
                && point.x >= rect.left
                && point.x < rect.right
                && point.y >= rect.top
                && point.y < rect.bottom
            {
                let event = match msg {
                    WM_RBUTTONUP => "video-context",
                    WM_LBUTTONUP => "video-click",
                    WM_MBUTTONUP => "video-middle",
                    WM_MOUSEWHEEL if (wp >> 16) as i16 > 0 => "video-up",
                    WM_MOUSEWHEEL => "video-down",
                    _ => "video-move",
                };
                let _ = (*window).emit(event, ());
                return 0;
            }
        }
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(video_mouse), id);
            drop(Box::from_raw(window));
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
    pub fn create(w: &WebviewWindow) -> Result<isize> {
        let parent = w.hwnd().map_err(|e| e.to_string())?.0;
        let child = unsafe {
            CreateWindowExW(
                0,
                windows_sys::core::w!("STATIC"),
                ptr::null(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_DISABLED | 4,
                0,
                0,
                640,
                360,
                parent,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if child.is_null() {
            return Err("视频窗口创建失败".into());
        }
        unsafe {
            let window = Box::into_raw(Box::new(w.clone()));
            if SetWindowSubclass(parent, Some(video_mouse), child as usize, window as usize) == 0 {
                drop(Box::from_raw(window));
                return Err("无法初始化视频右键菜单".into());
            }
        }
        Ok(child as isize)
    }
    pub fn position(_: &WebviewWindow, view: isize, r: [f64; 4], scale: f64, show: bool) {
        // Snap the two edges independently to avoid a one-pixel gap at fractional DPI.
        let [left, top, width, height] = r;
        let [x, y, right, bottom] =
            [left, top, left + width, top + height].map(|v| (v * scale).round() as i32);
        let (w, h) = (right - x, bottom - y);
        unsafe {
            SetWindowPos(
                view as _,
                HWND_TOP,
                x,
                y,
                w.max(1),
                h.max(1),
                SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
            );
        }
    }
}
#[cfg(target_os = "macos")]
pub mod platform {
    use super::*;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{NSView, NSWindow};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    pub fn create(w: &WebviewWindow) -> Result<isize> {
        let window = unsafe { &*(w.ns_window().map_err(|e| e.to_string())? as *const NSWindow) };
        let view = NSView::new(MainThreadMarker::new().ok_or("主线程不可用")?);
        view.setHidden(true);
        unsafe {
            window.contentView().ok_or("窗口不可用")?.addSubview(&view);
        }
        Ok(Retained::as_ptr(&view) as isize)
    }
    pub fn position(_: &WebviewWindow, view: isize, r: [f64; 4], _: f64, show: bool) {
        let view = unsafe { &*(view as *const NSView) };
        let [x, y, w, h] = r;
        if let Some(parent) = unsafe { view.superview() } {
            view.setFrame(NSRect::new(
                NSPoint::new(x, parent.bounds().size.height - y - h),
                NSSize::new(w, h),
            ));
            view.setHidden(!show);
        }
    }
}
