use crate::{err, lock, vault::Config, Player, Result, Shared};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path, sync::LazyLock};

pub static DEFAULTS: LazyLock<Config> =
    LazyLock::new(|| toml::from_str(include_str!("../config.toml")).unwrap());

type Options = BTreeMap<String, String>;
impl Config {
    pub fn complete(&mut self) {
        if self
            .prefs
            .get("logoText")
            .is_some_and(|s| s == "从一句台词开始")
        {
            self.prefs.remove("logoText");
        }
        // Pre-0.6 installations shipped a disabled and unreliable fullscreen timer.
        if !self.prefs.contains_key("fullscreenVersion") {
            self.prefs.insert("hideDeck".into(), json!(true));
        }
        for (key, default) in &DEFAULTS.keys {
            self.keys
                .entry(key.clone())
                .or_insert_with(|| default.clone());
        }
        for (dst, src) in [
            (&mut self.prefs, &DEFAULTS.prefs),
            (&mut self.mpv, &DEFAULTS.mpv),
        ] {
            dst.retain(|key, _| src.contains_key(key));
            for (key, default) in src {
                let value = dst.entry(key.clone()).or_insert_with(|| default.clone());
                if std::mem::discriminant(value) != std::mem::discriminant(default) {
                    *value = default.clone();
                }
            }
        }
    }
    pub fn formats(&self) -> Result<Vec<&str>> {
        let list = self.prefs["formats"]
            .as_str()
            .unwrap_or_default()
            .split([',', '，', ' '])
            .map(|x| x.trim().trim_start_matches('.'))
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>();
        if list.is_empty()
            || list
                .iter()
                .any(|s| s.len() > 16 || !s.bytes().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err("请填写用逗号分隔的文件扩展名".into());
        }
        Ok(list)
    }
    fn options(&self) -> Result<Options> {
        if !matches!(
            self.prefs["playbackEngine"].as_str(),
            Some("mpv" | "lav" | "madvr")
        ) || !matches!(
            self.prefs["lavHwdec"].as_str(),
            Some("system" | "none" | "cuda" | "dxva2" | "d3d11")
        ) {
            return Err("请选择有效的播放内核和 LAV 硬解模式".into());
        }
        let mut out = Options::new();
        for k in DEFAULTS.mpv.keys() {
            let v = &self.mpv[k];
            let s = match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => if *b { "yes" } else { "no" }.to_owned(),
                _ => v.to_string(),
            };
            out.insert(k.clone(), s);
        }
        let mut put = |k: &str, v: String| {
            out.insert(k.to_string(), v);
        };
        let pref = &self.prefs;
        let number = |k: &str| pref[k].as_f64().unwrap_or_default();
        let enabled = |k: &str| pref[k] == true;
        let text = |k: &str| pref[k].as_str().unwrap_or_default();
        let align = number("alignment") as usize;
        if !(1..=9).contains(&align) {
            return Err("字幕对齐位置无效".into());
        }
        let x = (align - 1) % 3;
        let y = (align - 1) / 3;
        put("sub-align-x", ["left", "center", "right"][x].into());
        put("sub-align-y", ["bottom", "center", "top"][y].into());
        put(
            "sub-margin-x",
            number(if x == 2 { "right" } else { "left" }).to_string(),
        );
        put(
            "sub-margin-y",
            number(if y == 2 { "top" } else { "bottom" }).to_string(),
        );
        put(
            "sub-ass-force-margins",
            if self.mpv["sub-use-margins"] == true {
                "yes"
            } else {
                "no"
            }
            .into(),
        );
        let mut style = Vec::new();
        for (field, key) in [
            ("ScaleX", "scaleX"),
            ("ScaleY", "scaleY"),
            ("Angle", "angle"),
        ] {
            if pref[key] != DEFAULTS.prefs[key] {
                style.push(format!("{field}={}", number(key)))
            }
        }
        let language = text("language").trim();
        if !language.is_empty() {
            if language.len() > 12
                || !language
                    .bytes()
                    .all(|b| b.is_ascii_alphabetic() || b == b'-')
            {
                return Err("OpenType 语言请填写语言代码，如 zh、en 或 ja".into());
            }
            style.push(format!("Language={language}"));
        }
        for (name, key) in [
            ("primary", "sub-color"),
            ("outline", "sub-outline-color"),
            ("shadow", "sub-shadow-color"),
            ("secondary", ""),
        ] {
            let rgb = text(name).trim_start_matches('#');
            if rgb.len() != 6 || !rgb.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("无效的字幕颜色".into());
            }
            let a = (number(&format!("{name}Alpha")) * 255. / 100.).round() as u8;
            if key.is_empty() {
                if pref[name] != DEFAULTS.prefs[name]
                    || pref["secondaryAlpha"] != DEFAULTS.prefs["secondaryAlpha"]
                {
                    style.push(format!(
                        "SecondaryColour=&H{:02X}{}{}{}",
                        255 - a,
                        &rgb[4..],
                        &rgb[2..4],
                        &rgb[..2]
                    ));
                }
            } else {
                let color = format!("#{a:02X}{rgb}");
                if name == "shadow" {
                    put("sub-back-color", color.clone())
                }
                put(key, color)
            }
        }
        put("sub-ass-style-overrides", style.join(","));
        put("sub-delay", (number("subDelay") / 1000.).to_string());
        put("audio-delay", (number("audioDelay") / 1000.).to_string());
        put("demuxer-max-bytes", format!("{}MiB", number("cacheMB")));
        let mut af = Vec::new();
        for (name, filter) in [("gain", "volume"), ("bass", "bass"), ("treble", "treble")] {
            let n = number(name);
            if n != 0. {
                af.push(if name == "gain" {
                    format!("volume={n}dB")
                } else {
                    format!("{filter}=g={n}")
                })
            }
        }
        if enabled("normalize") {
            af.push("dynaudnorm=f=150:g=7".into())
        }
        let vf: Vec<_> = [
            ("flipH", "hflip"),
            ("flipV", "vflip"),
            ("sharpen", "unsharp"),
            ("denoise", "atadenoise"),
        ]
        .into_iter()
        .filter_map(|(k, v)| enabled(k).then_some(v.to_owned()))
        .collect();
        // CPU filters cannot read opaque GPU surfaces. Keep the saved decoder
        // preference intact and automatically restore it when filters are off.
        if !vf.is_empty() {
            match self.mpv["hwdec"].as_str() {
                Some(mode @ ("d3d11va" | "nvdec" | "dxva2" | "vulkan")) => {
                    put("hwdec", format!("{mode}-copy"))
                }
                Some("auto-safe" | "auto") => put("hwdec", "auto-copy".into()),
                _ => {}
            }
        }
        // Direct names allow mpv to validate the selected video filters immediately.
        put("vf", vf.join(","));
        put(
            "af",
            if af.is_empty() {
                String::new()
            } else {
                format!("lavfi=[{}]", af.join(","))
            },
        );
        let shader = text("shader");
        if !shader.is_empty()
            && (shader.contains(';')
                || !Path::new(shader).is_file()
                || !shader.to_lowercase().ends_with(".glsl"))
        {
            return Err("请选择有效的本地 .glsl 着色器，或清空路径".into());
        }
        put("glsl-shaders", shader.into());
        Ok(out)
    }
}
impl Player {
    // Apply only changed defaults. Preserve the current track, visibility and manual timing.
    pub fn apply_config(&mut self, next: &Config, before: Option<&Config>) -> Result<()> {
        next.formats()?;
        let options = next.options()?;
        let old = before.and_then(|c| c.options().ok()).unwrap_or_default();
        let mut previous: Vec<(&str, String)> = Vec::new();
        for (k, v) in &options {
            if old.get(k) == Some(v) || (self.surface == 0 && k == "vo") {
                continue;
            }
            let original = self.mpv_prop(k);
            if let Err(e) = self.put(k, v) {
                for (name, value) in previous.into_iter().rev() {
                    let _ = self.put(name, &value);
                }
                return Err(format!("{e}，请检查「{v}」"));
            }
            previous.push((k.as_str(), original));
        }
        self.sub_delay = options["sub-delay"].parse().unwrap_or_default();
        #[cfg(windows)]
        {
            self.output.engine = next.prefs["playbackEngine"]
                .as_str()
                .unwrap_or("mpv")
                .into();
            self.output.hardware = next.prefs["lavHwdec"].as_str().unwrap_or("system").into();
            self.output.vobsub = next.prefs["directVobSub"] == true;
        }
        Ok(())
    }
}
#[tauri::command]
pub async fn engine_info(state: Shared<'_>) -> Result<Value> {
    #[cfg(windows)]
    let system = crate::directshow::capabilities();
    #[cfg(not(windows))]
    let system = Value::Null;
    let p = lock(&state.player)?;
    let devices: Value = serde_json::from_str(&p.prop("audio-device-list"))
        .unwrap_or_else(|_| json!([{"name":"auto"}]));
    #[cfg(windows)]
    if let Some(ds) = &p.directshow {
        let mut current = ds.state()["directshow"].take();
        current["backend"] = json!("DirectShow · LAV");
        current["system"] = system;
        current["devices"] = devices;
        current["version"] = json!(p.prop("mpv-version"));
        current["notice"] = json!(p.notice);
        return Ok(current);
    }
    Ok(
        json!({"devices":devices,"system":system,"backend":"libmpv","version":p.prop("mpv-version"),"vo":p.prop("current-vo"),
        "hwdec":p.prop("hwdec-current"),"requested":p.prop("hwdec"),"ao":p.prop("current-ao"),
        "fps":p.prop("container-fps"),"sync":p.prop("avsync"),"notice":p.notice}),
    )
}
#[tauri::command]
pub async fn screenshot(state: Shared<'_>) -> Result<String> {
    let db = state.vault()?;
    let (dir, format, mode) = {
        let v = lock(&db)?;
        (
            v.root.join("screenshots"),
            v.config.mpv["screenshot-format"].clone(),
            v.config.prefs["shotMode"].clone(),
        )
    };
    let format = match format.as_str() {
        Some("png") => "png",
        Some("webp") => "webp",
        _ => "jpg",
    };
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(format!(
        "{}.{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%9f"),
        format
    ));
    let p = lock(&state.player)?;
    if !p.loaded {
        return Err("请先打开视频".into());
    }
    #[cfg(windows)]
    if p.directshow.is_some() {
        let source = p.path.clone();
        let time = p.num("time-pos");
        drop(p);
        let result = crate::media::program("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-ss",
                &time.to_string(),
                "-i",
                &source,
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-update",
                "1",
            ])
            .arg(&path)
            .output()
            .map_err(err)?;
        if !result.status.success() || !path.is_file() {
            return Err("DirectShow 原始视频帧截图失败".into());
        }
        return Ok(path.display().to_string());
    }
    p.cmd(&[
        "screenshot-to-file",
        &path.to_string_lossy(),
        mode.as_str().unwrap_or("subtitles"),
    ])?;
    Ok(path.display().to_string())
}

#[tauri::command]
pub fn font_names() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::{collections::BTreeSet, ptr::null_mut};
        use windows_sys::Win32::Graphics::Gdi::{
            EnumFontFamiliesExW, GetDC, ReleaseDC, DEFAULT_CHARSET, LOGFONTW, TEXTMETRICW,
        };
        // EnumFontFamiliesExW calls the callback synchronously with our local set.
        unsafe extern "system" fn collect(
            font: *const LOGFONTW,
            _: *const TEXTMETRICW,
            _: u32,
            param: isize,
        ) -> i32 {
            let face = &(*font).lfFaceName;
            let n = face.iter().position(|c| *c == 0).unwrap_or(face.len());
            let name = String::from_utf16_lossy(&face[..n]);
            if !name.is_empty() && !name.starts_with('@') {
                (*(param as *mut BTreeSet<String>)).insert(name);
            }
            1
        }
        let mut names = BTreeSet::<String>::new();
        let filter = LOGFONTW {
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        unsafe {
            let dc = GetDC(null_mut());
            if !dc.is_null() {
                EnumFontFamiliesExW(
                    dc,
                    &filter,
                    Some(collect),
                    (&mut names as *mut BTreeSet<String>) as isize,
                    0,
                );
                ReleaseDC(null_mut(), dc);
            }
        }
        names.into_iter().collect()
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_and_round_trip() {
        let mut c: Config = toml::from_str(
            "pause_on_mark=true\n[keys]\nmark='F7'\n[mpv]\nunknown='bad'\nsub-font-size=60",
        )
        .unwrap();
        c.complete();
        assert_eq!(c.keys["mark"], "F7");
        assert!(c.keys.contains_key("settings"));
        assert!(c.pause_on_mark);
        assert_eq!(c.mpv["sub-font-size"], 60);
        assert!(!c.mpv.contains_key("unknown"));
        let saved: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        assert_eq!(saved.options().unwrap(), c.options().unwrap());
    }
    #[test]
    fn fullscreen_and_output_preferences_survive_round_trips() {
        let mut c: Config = toml::from_str("[prefs]\nhideDeck = false").unwrap();
        c.complete();
        assert_eq!(c.prefs["hideDeck"], true);
        c.prefs.insert("hideDeck".into(), json!(false));
        c.prefs.insert("playbackEngine".into(), json!("madvr"));
        c.prefs.insert("lavHwdec".into(), json!("d3d11"));
        c.prefs.insert("railWidth".into(), json!(384));
        let mut next: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        next.complete();
        assert_eq!(next.prefs, c.prefs);
        assert!(next.options().is_ok());
        next.prefs.insert("playbackEngine".into(), json!("unknown"));
        assert!(next.options().is_err());
    }
    #[test]
    fn nvdec_copy_is_limited_to_cpu_video_filters() {
        let mut c = DEFAULTS.clone();
        c.mpv.insert("hwdec".into(), json!("nvdec"));
        assert_eq!(c.options().unwrap()["hwdec"], "nvdec");
        c.prefs.insert("sharpen".into(), json!(true));
        assert_eq!(c.options().unwrap()["hwdec"], "nvdec-copy");
        c.prefs.insert("sharpen".into(), json!(false));
        assert_eq!(c.options().unwrap()["hwdec"], "nvdec");
    }
    #[test]
    fn subtitle_anchors_alpha_and_validation() {
        let mut c = DEFAULTS.clone();
        c.prefs.insert("alignment".into(), json!(9));
        c.prefs.insert("right".into(), json!(56));
        c.prefs.insert("primaryAlpha".into(), json!(50));
        c.prefs.insert("secondary".into(), json!("#ff7700"));
        let opts = c.options().unwrap();
        assert_eq!(opts["sub-align-x"], "right");
        assert_eq!(opts["sub-align-y"], "top");
        assert_eq!(opts["sub-margin-x"], "56");
        assert_eq!(opts["sub-color"], "#80ffffff");
        assert!(opts["sub-ass-style-overrides"].contains("SecondaryColour=&H000077ff"));
        c.prefs.insert("language".into(), json!("ja,Angle=80"));
        assert!(c.options().is_err());
        c.prefs.insert("formats".into(), json!("mp4,*"));
        assert!(c.formats().is_err());
    }
    #[test]
    #[ignore = "requires TEST_LIBMPV"]
    fn real_filters_and_rollback() {
        let mut p = Player::create(0).unwrap();
        p.apply_config(&DEFAULTS, None).unwrap();
        let mut c = DEFAULTS.clone();
        for key in ["flipH", "flipV", "denoise", "sharpen", "normalize"] {
            c.prefs.insert(key.into(), json!(true));
        }
        assert_eq!(c.options().unwrap()["hwdec"], "auto-copy");
        c.prefs.insert("subDelay".into(), json!(1250));
        c.mpv.insert("brightness".into(), json!(17));
        p.apply_config(&c, Some(&DEFAULTS)).unwrap();
        p.load(
            concat!(env!("CARGO_MANIFEST_DIR"), "/sample/Dusk.mkv"),
            2.,
            true,
        )
        .unwrap();
        for _ in 0..200 {
            p.status();
            if p.loaded && p.num("time-pos") >= 2. && p.prop("vid") == "1" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert_eq!(p.prop("vid"), "1");
        assert_eq!(p.num("sub-delay"), 1.25);
        assert!(p.prop("vf").contains("atadenoise"));
        p.action("delay", "0.7").unwrap();
        let mut invalid = c.clone();
        invalid.mpv.insert("brightness".into(), json!(15));
        invalid.mpv.insert("video-sync".into(), json!("invalid"));
        assert!(p.apply_config(&invalid, Some(&c)).is_err());
        assert_eq!(p.num("brightness"), 17.);
        assert_eq!(p.num("sub-delay"), 0.7);
        p.apply_config(&DEFAULTS, Some(&c)).unwrap();
        assert_eq!(p.prop("vf"), "");
    }
}
