//! One timeline drives the sidebar, native captions and note capture. All
//! times here are in subtitle milliseconds, before the player's global delay.
use crate::{
    err, lock,
    media::{self, Cue},
    vault::Config,
    Player, Result, Shared,
};
use serde::Serialize;
use std::{fmt::Write as _, io::Write, sync::Arc};
use tempfile::TempPath;

#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub start: u64,
    pub end: u64,
    pub text: String,
    pub en: String,
    pub zh: String,
}

fn han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{2fa1f}')
}
fn english(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphabetic())
}

// Keep mixed Chinese sentences (e.g. “我在看 BBC 新闻”) intact. Only split
// a single line at a plausible boundary between two standalone sentences.
fn inline(s: &str) -> Option<(&str, &str)> {
    let mut fallback = None;
    for (i, c) in s.char_indices() {
        if !(c.is_whitespace() || matches!(c, '|' | '/' | '。' | '？' | '！' | '.' | '?' | '!'))
        {
            continue;
        }
        let (a, b) = s.split_at(i + c.len_utf8());
        let a = a.trim_end_matches(['|', '/', ' ', '\t']);
        let b = b.trim_start_matches(['|', '/', ' ', '\t']);
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let pair = if !a.chars().any(han) && english(a) && b.starts_with(han) {
            (a, b)
        } else if a.chars().any(han)
            && !b.chars().any(han)
            && b.starts_with(|x: char| x.is_ascii_alphabetic())
        {
            (b, a)
        } else {
            continue;
        };
        if !c.is_whitespace() || a.ends_with(['。', '？', '！', '.', '?', '!']) {
            return Some(pair);
        }
        if pair.0.split_whitespace().count() >= 2 && !english(pair.1) {
            fallback = Some(pair);
        }
    }
    fallback
}

pub fn split(text: &str) -> (String, String) {
    let mut en = vec![];
    let mut zh = vec![];
    for s in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if !s.chars().any(han) {
            en.push(s);
        } else if let Some((a, b)) = inline(s) {
            en.push(a);
            zh.push(b);
        } else {
            zh.push(s);
        }
    }
    (en.join("\n"), zh.join("\n"))
}

impl From<Cue> for Line {
    fn from(c: Cue) -> Self {
        let (en, zh) = split(&c.text);
        Self {
            start: c.start,
            end: c.end,
            text: c.text,
            en,
            zh,
        }
    }
}

pub fn timeline(primary: Vec<Cue>, second: Vec<Cue>, offset: i64) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![];
    for c in primary {
        // ASS frequently stores the two language layers as simultaneous events.
        if let Some(prev) = lines
            .last_mut()
            .filter(|p| p.start == c.start && p.end == c.end)
        {
            prev.text.push('\n');
            prev.text.push_str(&c.text);
            (prev.en, prev.zh) = split(&prev.text);
        } else {
            lines.push(c.into());
        }
    }
    if second.is_empty() {
        return lines;
    }
    let mut i = 0;
    for c in second {
        let start = c.start.saturating_add_signed(offset);
        let end = c.end.saturating_add_signed(offset);
        if end <= start {
            continue;
        }
        while i < lines.len() && lines[i].end <= start {
            i += 1
        }
        let (en, zh) = split(&c.text);
        for line in lines[i..].iter_mut().take_while(|l| l.start < end) {
            let overlap = end.min(line.end).saturating_sub(start.max(line.start));
            if overlap * 3 < (line.end - line.start).min(end - start) {
                continue;
            }
            let target = if !zh.is_empty() && (!line.en.is_empty() || en.is_empty()) {
                (&mut line.zh, &zh)
            } else {
                (&mut line.en, &en)
            };
            if target.1.is_empty() || target.0.lines().any(|s| s == target.1) {
                continue;
            }
            if !target.0.is_empty() {
                target.0.push('\n')
            }
            target.0.push_str(target.1);
            line.text.push('\n');
            line.text.push_str(&c.text);
        }
    }
    lines
}

pub fn matching(lines: &[Line], time: u64) -> Option<&Line> {
    let past = &lines[..lines.partition_point(|c| c.start <= time)];
    past.iter().rev().find(|c| time < c.end).or_else(|| {
        past.iter()
            .max_by_key(|c| c.end)
            .filter(|c| time.saturating_sub(c.end) <= 1500)
    })
}

#[derive(Default)]
pub struct Study {
    pub lines: Arc<Vec<Line>>,
    pub sid: String,
    pub second: String,
    pub offset: i64,
    pub generation: u64,
    rendered: Vec<Rendered>,
}

struct Rendered {
    settings: String,
    file: TempPath,
    id: String,
}

fn stamp(ms: u64) -> String {
    let cs = (ms + 5) / 10;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

fn ass(lines: &[Line], cfg: &Config, mode: &str) -> String {
    let mut data = String::from("\u{feff}[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    let number = |key: &str| cfg.prefs[key].as_u64().unwrap_or_default();
    for (language, font) in [("en", "Segoe UI"), ("zh", "Microsoft YaHei")] {
        let color = cfg.prefs[&format!("{language}Color")]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches('#');
        let color = if color.len() == 6 && color.bytes().all(|v| v.is_ascii_hexdigit()) {
            color
        } else {
            "ffffff"
        };
        let size = number(&format!("{language}Size")).clamp(14, 96);
        let position = number(&format!("{language}Position")).clamp(5, 98);
        let margin = (100 - position) * 720 / 100;
        let _ = writeln!(data, "Style: {language},{font},{size},&H00{}{}{},&H00FFFFFF,&H0012110F,&H90000000,0,0,0,0,100,100,0,0,1,2,1,2,35,35,{margin},1", &color[4..], &color[2..4], &color[..2]);
    }
    data.push_str("\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    for line in lines {
        for (layer, language, s) in [(0, "en", &line.en), (1, "zh", &line.zh)] {
            if s.is_empty()
                || (mode == "zh" && language == "en")
                || (mode == "en" && language == "zh")
            {
                continue;
            }
            let clean = s
                .replace('\\', "＼")
                .replace('{', "｛")
                .replace('}', "｝")
                .replace('\r', "")
                .replace('\n', "\\N");
            let _ = writeln!(
                data,
                "Dialogue: {layer},{},{},{language},,0,0,0,,{clean}",
                stamp(line.start),
                stamp(line.end)
            );
        }
    }
    data
}

impl Player {
    pub fn original_sid(&self, native: String) -> String {
        if self.study.rendered.iter().any(|t| t.id == native) {
            self.study.sid.clone()
        } else {
            native
        }
    }

    pub fn is_study_track(&self, id: &str) -> bool {
        self.study.rendered.iter().any(|t| t.id == id)
    }

    pub fn reset_study(&mut self) {
        let old = std::mem::take(&mut self.study);
        self.study.generation = old.generation.wrapping_add(1);
        if old.rendered.is_empty() {
            return;
        }
        #[cfg(windows)]
        if let Some(ds) = &self.directshow {
            let _ = ds.action("study-sub", "");
            return;
        }
        if old.rendered.iter().any(|t| t.id == self.mpv_prop("sid")) {
            let _ = self.put("sid", &old.sid);
        }
        for track in old.rendered {
            let _ = self.cmd(&["sub-remove", &track.id]);
        }
    }

    fn render_subs(&mut self, cfg: &Config, mode: &str) -> Result<()> {
        let lines = &self.study.lines;
        if lines.is_empty() {
            return Ok(());
        }
        let native = mode == "original"
            || (mode == "dual"
                && self.study.second.is_empty()
                && !lines.iter().any(|l| !l.en.is_empty() && !l.zh.is_empty())
                && [
                    "enSize",
                    "zhSize",
                    "enColor",
                    "zhColor",
                    "enPosition",
                    "zhPosition",
                ]
                .iter()
                .all(|k| cfg.prefs[*k] == crate::preferences::DEFAULTS.prefs[*k]));
        let settings = format!(
            "{mode} {:?}",
            [
                "enSize",
                "zhSize",
                "enPosition",
                "zhPosition",
                "enColor",
                "zhColor"
            ]
            .map(|k| &cfg.prefs[k])
        );
        let known = self
            .study
            .rendered
            .iter()
            .position(|r| r.settings == settings);
        #[cfg(windows)]
        let ds = self.directshow.as_ref();
        if native {
            if self.study.rendered.is_empty() {
                return Ok(());
            }
            #[cfg(windows)]
            if let Some(ds) = ds {
                return ds.action("study-sub", "");
            }
            return self.put("sid", &self.study.sid);
        }
        if let Some(i) = known {
            let existing = &self.study.rendered[i];
            #[cfg(windows)]
            if let Some(ds) = ds {
                return ds.action("study-sub", &existing.file.to_string_lossy());
            }
            return self.put("sid", &existing.id);
        }
        let mut tmp = tempfile::Builder::new()
            .prefix("clipplayer-")
            .suffix(".ass")
            .tempfile()
            .map_err(err)?;
        tmp.write_all(ass(lines, cfg, mode).as_bytes())
            .map_err(err)?;
        let file = tmp.into_temp_path();
        let path = file.to_string_lossy();
        let mut id = String::new();
        #[cfg(windows)]
        if let Some(ds) = ds {
            ds.action("study-sub", &path)?;
            id = "directshow".to_owned();
        }
        if id.is_empty() {
            self.cmd(&["sub-add", &path, "select", "Clipplayer"])?;
            id = self.mpv_prop("sid");
        }
        self.study.rendered.push(Rendered { settings, file, id });
        Ok(())
    }
}

#[tauri::command]
pub async fn subtitles(
    state: Shared<'_>,
    path: String,
    sid: String,
    second: Option<String>,
    offset: Option<i64>,
) -> Result<Vec<Line>> {
    let second = second.unwrap_or_default();
    let offset = offset.unwrap_or_default().clamp(-600000, 600000);
    let (file, index, gen) = {
        let mut p = lock(&state.player)?;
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
                    index += 1
                }
                false
            })
            .ok_or("未选择字幕轨")?;
        let (file, index) = match track["external"].as_str() {
            Some(s) if !s.is_empty() => (s.to_owned(), 0),
            _ => (path.clone(), index),
        };
        p.reset_study();
        (file, index, p.study.generation)
    };
    let (lines, second) = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let extra = if second.is_empty() {
            vec![]
        } else {
            if !std::path::Path::new(&second)
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "srt" | "vtt" | "ass" | "ssa" | "sub"
                    )
                })
            {
                return Err("请选择第二份文本字幕文件".into());
            }
            let cues = media::read_cues(&second, 0)?;
            if cues.is_empty() {
                return Err("第二份字幕没有可用文本".into());
            }
            cues
        };
        Ok((
            timeline(media::read_cues(&file, index)?, extra, offset),
            second,
        ))
    })
    .await
    .map_err(err)??;
    let mut p = lock(&state.player)?;
    if !p.loaded || p.path != path || p.prop("sid") != sid || p.study.generation != gen {
        return Err("字幕轨已变更".into());
    }
    p.study.lines = Arc::new(lines.clone());
    p.study.sid = sid;
    p.study.second = second;
    p.study.offset = offset;
    Ok(lines)
}

#[tauri::command]
pub async fn show_subtitles(
    state: Shared<'_>,
    path: String,
    sid: String,
    mode: String,
) -> Result<()> {
    if !matches!(mode.as_str(), "en" | "zh" | "dual" | "original") {
        return Err("显示模式无效".into());
    }
    let db = state.vault()?;
    let cfg = lock(&db)?.config.clone();
    let mut p = lock(&state.player)?;
    if !p.loaded || p.path != path || p.study.sid != sid || p.prop("sid") != sid {
        return Ok(());
    }
    p.render_subs(&cfg, &mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cue(start: u64, end: u64, text: &str) -> Cue {
        Cue {
            start,
            end,
            text: text.into(),
        }
    }
    #[test]
    fn both_orders_ass_and_single_lines() {
        for s in [
            "Here we go!\n出发！",
            "出发！\nHere we go!",
            "Here we go! 出发！",
            "出发！Here we go!",
            "Here we go! | 出发！",
        ] {
            assert_eq!(split(s), ("Here we go!".into(), "出发！".into()), "{s}");
        }
        assert_eq!(split("我们在看 BBC 新闻。").1, "我们在看 BBC 新闻。");
        assert_eq!(split("I am\nhere.").0, "I am\nhere.");
        let rows = timeline(vec![cue(0, 1500, "你好"), cue(0, 1500, "Hi")], vec![], 0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "你好\nHi");
    }
    #[test]
    fn current_gap_and_delayed_secondary() {
        let rows = timeline(
            vec![cue(223, 4923, "First"), cue(5223, 9923, "Second")],
            vec![cue(1223, 5923, "甲"), cue(6223, 10923, "乙")],
            -1000,
        );
        for t in [2625, 4923, 5083] {
            assert_eq!(matching(&rows, t).unwrap().zh, "甲")
        }
        assert_eq!(matching(&rows, 5458).unwrap().zh, "乙");
        assert!(matching(&rows, 12000).is_none());
        assert!(matching(&rows, 100).is_none());
        let dual = ass(&rows, &crate::preferences::DEFAULTS, "dual");
        assert!(dual.contains("First") && dual.contains("甲"));
        assert!(!ass(&rows, &crate::preferences::DEFAULTS, "en").contains("乙"));
        assert!(!ass(&rows, &crate::preferences::DEFAULTS, "zh").contains(",,Second"));
    }
}
