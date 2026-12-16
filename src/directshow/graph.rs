use super::evr::Evr;
use super::{filters::*, Launch};
use crate::{err, media, Result};
use serde_json::{json, Value};
use std::{path::Path, sync::mpsc};
use windows::Win32::{
    Media::{
        DirectShow::*,
        MediaFoundation::{CLSID_DSoundRender, CLSID_EnhancedVideoRenderer, CLSID_FilterGraph},
    },
    System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
};
use windows_core::{Interface, HSTRING, PWSTR};
use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};

const TICKS: f64 = 10_000_000.;
#[derive(Debug)]
struct Track {
    id: String,
    index: i32,
    kind: &'static str,
    name: String,
    external: String,
}

fn language(code: &str) -> &str {
    match code {
        "en" => "eng",
        "zh" | "zho" => "chi",
        "ja" => "jpn",
        "ko" => "kor",
        "de" | "deu" => "ger",
        "fr" | "fra" => "fre",
        "es" => "spa",
        v => v,
    }
}

fn preferred<'a>(tracks: &'a [Track], kind: &str, prefs: &str) -> Option<&'a Track> {
    let prefs = prefs.to_ascii_lowercase();
    prefs
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .find_map(|code| {
            let code = language(code.split('-').next().unwrap_or_default());
            tracks.iter().find(|t| {
                t.kind == kind
                    && t.name.split('[').skip(1).any(|s| {
                        s.split_once(']')
                            .is_some_and(|(tag, _)| language(&tag.to_ascii_lowercase()) == code)
                    })
            })
        })
}

fn track_list(select: &IAMStreamSelect) -> Result<(Vec<Track>, String, String)> {
    let mut list = Vec::new();
    let (mut aid, mut sid) = ("no".to_owned(), "no".to_owned());
    for i in 0..unsafe { select.Count() }.map_err(err)? as i32 {
        let (mut flags, mut group, mut name) = (0, 0, PWSTR::null());
        let title = unsafe {
            select
                .Info(
                    i,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut group),
                    Some(&mut name),
                    None,
                    None,
                )
                .map_err(err)?;
            let title = if name.is_null() {
                String::new()
            } else {
                name.to_string().unwrap_or_default()
            };
            CoTaskMemFree(Some(name.0.cast()));
            title
        };
        // LAV's IAMStreamSelect also lists chapters, video and two virtual
        // subtitle items. Only real streams count towards FFmpeg stream indices.
        let (kind, selected) = match group {
            1 => ("audio", &mut aid),
            2 if !matches!(
                title.as_str(),
                "S: No subtitles" | "S: Forced Subtitles (auto)"
            ) =>
            {
                ("sub", &mut sid)
            }
            _ => continue,
        };
        let id = (1 + list.iter().filter(|t: &&Track| t.kind == kind).count()).to_string();
        if flags & AMSTREAMSELECTINFO_ENABLED.0 as u32 != 0 {
            *selected = id.clone();
        }
        list.push(Track {
            id,
            index: i,
            kind,
            name: title
                .trim_start_matches("A: ")
                .trim_start_matches("S: ")
                .to_owned(),
            external: String::new(),
        });
    }
    Ok((list, aid, sid))
}

enum Renderer {
    Madvr(IVideoWindow),
    Evr(Evr),
}

pub struct Graph {
    _graph: IGraphBuilder,
    control: IMediaControl,
    seek: IMediaSeeking,
    events: IMediaEvent,
    window: Renderer,
    video: IBaseFilter,
    sound: Option<IBasicAudio>,
    subtitles: Option<VobSub>,
    streams: IAMStreamSelect,
    tracks: Vec<Track>,
    start: Launch,
    aspect: f64,
    size: (i32, i32),
    shown: bool,
    duration: f64,
    fps: f64,
    aid: String,
    sid: String,
    eof: bool,
    pending: Option<mpsc::Receiver<Vec<media::Cue>>>,
    cues: Vec<media::Cue>,
    loop_a: Option<f64>,
    loop_b: Option<f64>,
}
impl Drop for Graph {
    fn drop(&mut self) {
        unsafe {
            let _ = self.control.Stop();
            if let Renderer::Madvr(win) = &self.window {
                let _ = win.SetVisible(OAFALSE.0);
                let _ = win.SetOwner(0);
            }
        }
    }
}

impl Graph {
    pub fn open(start: Launch) -> Result<Self> {
        if !Path::new(&start.path).is_absolute() || !Path::new(&start.path).is_file() {
            return Err("影片路径无效".into());
        }
        let mut owner = 0;
        unsafe {
            GetWindowThreadProcessId(start.host as _, &mut owner);
        }
        if owner == 0 || owner != start.parent {
            return Err("视频窗口已关闭".into());
        }
        let graph: IGraphBuilder =
            unsafe { CoCreateInstance(&CLSID_FilterGraph, None, CLSCTX_INPROC_SERVER) }
                .map_err(err)?;
        let source = add(&graph, &SOURCE, "LAV Splitter Source")?;
        let loader: IFileSourceFilter = source.cast().map_err(err)?;
        unsafe { loader.Load(&HSTRING::from(&start.path), None) }
            .map_err(|e| format!("LAV 无法打开影片：{e}"))?;
        let streams: IAMStreamSelect = source.cast().map_err(err)?;
        let (tracks, mut aid, mut sid) =
            track_list(&streams).map_err(|e| format!("LAV 选轨：{e}"))?;
        // Select before connecting the audio decoder so it negotiates the
        // requested track's codec and channel layout from the start.
        for (kind, prefs, selected) in [
            ("audio", &start.audio_languages, &mut aid),
            ("sub", &start.subtitle_languages, &mut sid),
        ] {
            if let Some(track) = preferred(&tracks, kind, prefs) {
                if track.id != *selected
                    && unsafe { streams.Enable(track.index, AMSTREAMSELECTENABLE_ENABLE.0 as u32) }
                        .is_ok()
                {
                    *selected = track.id.clone();
                }
            }
        }
        let video = add(&graph, &VIDEO, "LAV Video Decoder")?;
        configure_video(&video, &start.hardware)?;
        connect(&graph, &source, &video, "LAV 视频")?;
        let sound = if tracks.iter().any(|t| t.kind == "audio") {
            let audio = add(&graph, &AUDIO, "LAV Audio Decoder")?;
            let output = add(&graph, &CLSID_DSoundRender, "DirectSound")?;
            connect(&graph, &source, &audio, "LAV 音频")?;
            connect(&graph, &audio, &output, "DirectSound")?;
            Some(graph.cast::<IBasicAudio>().map_err(err)?)
        } else {
            None
        };
        let renderer = if start.madvr {
            add(&graph, &MADVR, "madVR")?
        } else {
            add(
                &graph,
                &CLSID_EnhancedVideoRenderer,
                "Enhanced Video Renderer",
            )?
        };
        let display = if start.madvr {
            None
        } else {
            Some(Evr::new(&renderer, start.host)?)
        };
        let subtitles = if start.vobsub {
            let sub = add(&graph, &VOBSUB, "DirectVobSub")?;
            connect(&graph, &video, &sub, "DirectVobSub 视频")?;
            if tracks.iter().any(|t| t.kind == "sub") {
                connect(&graph, &source, &sub, "DirectVobSub 字幕")?;
            }
            connect(&graph, &sub, &renderer, "字幕与渲染器")?;
            Some(sub.cast::<VobSub>().map_err(err)?)
        } else {
            connect(&graph, &video, &renderer, "视频渲染器")?;
            None
        };
        if sid == "no" {
            if let Some(track) = tracks.iter().find(|t| t.kind == "sub") {
                if unsafe { streams.Enable(track.index, AMSTREAMSELECTENABLE_ENABLE.0 as u32) }
                    .is_ok()
                {
                    sid = track.id.clone();
                }
            }
        }
        if let Some(sub) = &subtitles {
            sub.embedded()?;
            sub.visible(start.visible && sid != "no")?;
            sub.delay(start.delay)?;
        }
        let basic = graph.cast::<IBasicVideo>().ok();
        let control: IMediaControl = graph.cast().map_err(err)?;
        let seek: IMediaSeeking = graph.cast().map_err(err)?;
        let events = graph.cast().map_err(err)?;
        let mut width = 0;
        let mut height = 0;
        let window = match display {
            Some(evr) => Renderer::Evr(evr),
            None => unsafe {
                let video_window: IVideoWindow = graph.cast().map_err(err)?;
                let _ = video_window.SetAutoShow(OAFALSE.0);
                video_window
                    .SetOwner(start.host)
                    .map_err(|e| format!("无法嵌入视频：{e}"))?;
                video_window
                    .SetWindowStyle((WS_CHILD | WS_CLIPSIBLINGS) as i32)
                    .map_err(|e| format!("DirectShow 窗口样式：{e}"))?;
                Renderer::Madvr(video_window)
            },
        };
        let (duration, mut fps) = unsafe {
            if let Ok(v) = graph.cast::<IBasicVideo2>() {
                let _ = v.GetPreferredAspectRatio(&mut width, &mut height);
            }
            if width <= 0 || height <= 0 {
                if let Some(basic) = &basic {
                    let _ = basic.GetVideoSize(&mut width, &mut height);
                }
            }
            let period = basic.and_then(|v| v.AvgTimePerFrame().ok()).unwrap_or(0.);
            (
                seek.GetDuration().map_err(|e| format!("读取时长：{e}"))? as f64 / TICKS,
                if period > 0. { 1. / period } else { 0. },
            )
        };
        if fps <= 0. {
            fps = video_rate(&video).unwrap_or(0.);
        }
        if duration <= 0. {
            return Err("无法读取影片时长".into());
        }
        let aspect = if width > 0 && height > 0 {
            width as f64 / height as f64
        } else {
            16. / 9.
        };
        let mut g = Self {
            _graph: graph,
            control,
            seek,
            events,
            window,
            video,
            sound,
            subtitles,
            streams,
            tracks,
            start,
            aspect,
            size: (0, 0),
            shown: false,
            duration,
            fps,
            aid,
            sid,
            eof: false,
            pending: None,
            cues: vec![],
            loop_a: None,
            loop_b: None,
        };
        g.resize().map_err(|e| format!("定位视频：{e}"))?;
        g.set_volume().map_err(|e| format!("音量设置：{e}"))?;
        unsafe {
            if let Renderer::Madvr(win) = &g.window {
                win.SetVisible(OATRUE.0)
                    .map_err(|e| format!("显示视频：{e}"))?;
            }
            g.control
                .Pause()
                .map_err(|e| format!("DirectShow 无法预缓冲：{e}"))?;
            if g.start.time > 0. {
                g.seek_to(g.start.time)
                    .map_err(|e| format!("恢复进度：{e}"))?;
            }
            if (g.start.speed - 1.).abs() > 0.001 {
                g.seek.SetRate(g.start.speed).map_err(err)?;
            }
            if !g.start.paused {
                g.control.Run().map_err(err)?;
            }
        }
        g.read_cues();
        Ok(g)
    }

    fn resize(&mut self) -> Result<()> {
        let mut area = RECT::default();
        if unsafe { GetClientRect(self.start.host as _, &mut area) } == 0 {
            return Err("视频窗口已关闭".into());
        }
        let (w, h) = (area.right.max(1), area.bottom.max(1));
        let shown = unsafe { IsWindowVisible(self.start.host as _) } != 0;
        if self.size == (w, h) && self.shown == shown {
            return Ok(());
        }
        self.shown = shown;
        if !shown && self.size != (0, 0) {
            return Ok(());
        }
        let width = w.min((h as f64 * self.aspect).round() as i32).max(1);
        let height = h.min((w as f64 / self.aspect).round() as i32).max(1);
        unsafe {
            match &mut self.window {
                Renderer::Madvr(win) => {
                    win.SetWindowPosition((w - width) / 2, (h - height) / 2, width, height)
                }
                Renderer::Evr(evr) => {
                    evr.resize(w, h)?;
                    Ok(())
                }
            }
        }
        .map_err(err)?;
        self.size = (w, h);
        Ok(())
    }

    fn time(&self) -> Result<f64> {
        unsafe { self.seek.GetCurrentPosition() }
            .map(|v| (v as f64 / TICKS).clamp(0., self.duration))
            .map_err(err)
    }
    fn seek_to(&mut self, time: f64) -> Result<()> {
        let mut ticks = (time.clamp(0., self.duration) * TICKS).round() as i64;
        unsafe {
            self.seek.SetPositions(
                Some(&mut ticks),
                AM_SEEKING_AbsolutePositioning.0 as u32,
                None,
                0,
            )
        }
        .map_err(err)?;
        self.eof = false;
        if let Renderer::Evr(evr) = &mut self.window {
            evr.invalidate();
        }
        Ok(())
    }
    fn pause(&mut self, paused: bool) -> Result<()> {
        unsafe {
            if paused {
                self.control.Pause()
            } else {
                self.control.Run()
            }
        }
        .map_err(err)?;
        self.start.paused = paused;
        Ok(())
    }
    fn set_volume(&self) -> Result<()> {
        if let Some(audio) = &self.sound {
            // IBasicAudio uses hundredths of a dB, 0 is full scale.
            let db = if self.start.mute || self.aid == "no" || self.start.volume <= 0. {
                -10000
            } else {
                (2000. * (self.start.volume / 100.).log10())
                    .round()
                    .clamp(-10000., 0.) as i32
            };
            unsafe { audio.SetVolume(db) }.map_err(err)?;
        }
        Ok(())
    }
    fn read_cues(&mut self) {
        self.cues.clear();
        self.pending = None;
        let Some(t) = self
            .tracks
            .iter()
            .find(|t| t.kind == "sub" && t.id == self.sid)
        else {
            return;
        };
        let (path, index) = if t.external.is_empty() {
            (
                self.start.path.clone(),
                self.sid.parse::<usize>().unwrap_or(1) - 1,
            )
        } else {
            (t.external.clone(), 0)
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(media::read_cues(&path, index).unwrap_or_default());
        });
    }
    fn cue(&self, time: f64) -> Option<&media::Cue> {
        let ms = ((time - self.start.delay) * 1000.).round() as u64;
        let i = self.cues.partition_point(|c| c.start <= ms);
        i.checked_sub(1)
            .and_then(|i| self.cues.get(i))
            .filter(|c| c.end > ms)
    }

    pub fn tick(&mut self) -> Result<()> {
        self.resize()?;
        if self.shown && matches!(self.window, Renderer::Evr(_)) {
            let t = self.time()?;
            if let Renderer::Evr(evr) = &mut self.window {
                evr.present(t, self.fps)?;
            }
        }
        if let Some(rx) = &self.pending {
            if let Ok(data) = rx.try_recv() {
                self.cues = data;
                self.pending = None;
            }
        }
        let (mut code, mut a, mut b) = (0, 0, 0);
        while unsafe { self.events.GetEvent(&mut code, &mut a, &mut b, 0) }.is_ok() {
            let _ = unsafe { self.events.FreeEventParams(code, a, b) };
            match code as u32 {
                EC_COMPLETE => {
                    if let Some(start) = self.loop_a.filter(|_| self.loop_b.is_some()) {
                        self.seek_to(start)?;
                        self.pause(false)?;
                    } else {
                        self.eof = true;
                        self.pause(true)?;
                    }
                }
                EC_ERRORABORT | EC_ERRORABORTEX => {
                    return Err(format!("DirectShow 播放失败 ({a:#x})"))
                }
                _ => {}
            }
        }
        if let (Some(start), Some(end)) = (self.loop_a, self.loop_b) {
            if !self.start.paused && self.time()? >= end {
                self.seek_to(start)?;
            }
        }
        Ok(())
    }

    fn track(&mut self, kind: &str, id: &str) -> Result<()> {
        let stream = self.tracks.iter().find(|t| t.kind == kind && t.id == id);
        if id != "no" {
            let t = stream.ok_or("找不到该轨道")?;
            if t.external.is_empty() {
                unsafe {
                    self.streams
                        .Enable(t.index, AMSTREAMSELECTENABLE_ENABLE.0 as u32)
                }
                .map_err(err)?;
                if let Some(sub) = self.subtitles.as_ref().filter(|_| kind == "sub") {
                    sub.embedded()?;
                }
            } else {
                self.subtitles
                    .as_ref()
                    .ok_or("未启用 DirectVobSub")?
                    .external(&t.external)?;
            }
        }
        if kind == "audio" {
            self.aid = id.into();
            self.set_volume()?;
        } else {
            self.sid = id.into();
            self.start.visible = id != "no";
            if let Some(sub) = &self.subtitles {
                sub.visible(self.start.visible)?;
            }
            self.read_cues();
        }
        Ok(())
    }

    pub fn action(&mut self, op: &str, value: &str) -> Result<()> {
        let val = || {
            value
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or("无效数字")
        };
        match op {
            "status" => {}
            "pause" => self.pause(value != "no")?,
            "toggle" => {
                if self.eof {
                    self.seek_to(0.)?;
                    self.pause(false)?;
                } else {
                    self.pause(!self.start.paused)?;
                }
            }
            "mute" => {
                self.start.mute = !self.start.mute;
                self.set_volume()?;
            }
            "volume" => {
                self.start.volume = val()?.clamp(0., 100.);
                self.start.mute = false;
                self.set_volume()?;
            }
            "speed" => {
                let rate = val()?.clamp(0.25, 4.);
                unsafe { self.seek.SetRate(rate) }
                    .map_err(|e| format!("此滤镜组合不支持该速度：{e}"))?;
                self.start.speed = rate;
            }
            "seek" | "skip" | "back" | "forward" | "previous" | "next" | "sync-seek" => {
                let time = self.time()?;
                let target = match op {
                    "seek" | "sync-seek" => val()?,
                    "skip" => time + val()?.clamp(-300., 300.),
                    "back" | "forward" => {
                        self.pause(true)?;
                        let fps = if self.fps > 0. { self.fps } else { 24. };
                        time + if op == "back" { -1. / fps } else { 1. / fps }
                    }
                    _ => {
                        let here = (time - self.start.delay) * 1000.;
                        let c = if op == "previous" {
                            self.cues
                                .iter()
                                .rev()
                                .find(|c| (c.start as f64) < here - 100.)
                        } else {
                            self.cues.iter().find(|c| c.start as f64 > here + 20.)
                        };
                        c.ok_or("没有相邻的文本字幕")?.start as f64 / 1000. + self.start.delay
                    }
                };
                if op != "sync-seek" {
                    self.loop_a = None;
                    self.loop_b = None;
                }
                self.seek_to(target)?;
            }
            "ab-loop-a" | "ab-loop-b" => {
                let mark = if value == "no" {
                    None
                } else {
                    Some(val()?.clamp(0., self.duration))
                };
                if op == "ab-loop-a" {
                    self.loop_a = mark;
                } else {
                    self.loop_b = mark;
                }
            }
            "repeat" => {
                if self.loop_b.is_some() {
                    self.loop_a = None;
                    self.loop_b = None;
                } else {
                    let c = self
                        .cue(self.time()?)
                        .ok_or("请在有文本字幕的台词处开启复读")?;
                    let from = (c.start as f64 / 1000. + self.start.delay).max(0.);
                    let to = c.end as f64 / 1000. + self.start.delay;
                    self.seek_to(from)?;
                    self.loop_a = Some(from);
                    self.loop_b = Some(to);
                    self.pause(false)?;
                }
            }
            "aid" => self.track("audio", value)?,
            "sid" => self.track("sub", value)?,
            "study-sub" => {
                // DirectVobSub can still be rendering a queued sample while
                // paused. Release it before swapping the ASS source, then
                // restore both playback position and pause state.
                let at = self.time()?;
                let pause = self.start.paused;
                let sub = self
                    .subtitles
                    .as_ref()
                    .ok_or("画面双语字幕需要 DirectVobSub 或 libmpv，右栏仍可学习")?;
                unsafe {
                    self.control.Stop().map_err(err)?;
                }
                let change = (|| -> Result<()> {
                    if value.is_empty() {
                        if let Some(t) = self
                            .tracks
                            .iter()
                            .find(|t| t.kind == "sub" && t.id == self.sid)
                        {
                            if t.external.is_empty() {
                                sub.embedded()?
                            } else {
                                sub.external(&t.external)?
                            }
                        }
                    } else {
                        sub.external(value)?;
                    }
                    sub.delay(self.start.delay)?;
                    sub.visible(self.start.visible)?;
                    Ok(())
                })();
                self.seek_to(at)?;
                self.pause(pause)?;
                change?;
            }
            "sub" => {
                let sub = self
                    .subtitles
                    .as_ref()
                    .ok_or("当前仅显示右栏文字，请启用 DirectVobSub 或切换到 libmpv")?;
                if self.sid == "no" {
                    return Err("请先选择字幕轨".into());
                }
                sub.visible(!self.start.visible)?;
                self.start.visible = !self.start.visible;
            }
            "delay" => {
                let seconds = val()?.clamp(-600., 600.);
                if let Some(sub) = &self.subtitles {
                    sub.delay(seconds)?;
                }
                self.start.delay = seconds;
            }
            "subtitle" if Path::new(value).is_absolute() && Path::new(value).is_file() => {
                if self.subtitles.is_none() {
                    return Err(
                        "DirectShow 加载外挂字幕需要 DirectVobSub，也可以切换到 libmpv".into(),
                    );
                }
                let id = if let Some(t) = self.tracks.iter().find(|t| t.external == value) {
                    t.id.clone()
                } else {
                    let id =
                        (self.tracks.iter().filter(|t| t.kind == "sub").count() + 1).to_string();
                    self.tracks.push(Track {
                        id: id.clone(),
                        index: -1,
                        kind: "sub",
                        name: String::new(),
                        external: value.into(),
                    });
                    id
                };
                self.track("sub", &id)?;
            }
            _ => return Err("当前播放内核不支持此操作".into()),
        }
        // DirectVobSub draws into decoded samples. Re-preroll the current
        // frame so a paused picture also reflects a new track or offset.
        if self.start.paused && !self.eof && matches!(op, "sid" | "sub" | "subtitle" | "delay") {
            self.seek_to(self.time()?)?;
        }
        Ok(())
    }

    pub fn snapshot(&self) -> Result<Value> {
        let time = self.time()?;
        let sub = self.cue(time).map(|c| c.text.as_str()).unwrap_or_default();
        let tracks:Vec<_> = self.tracks.iter().map(|t|json!({
            "id":t.id,"kind":t.kind,"title":t.name,"external":t.external,"lang":"","codec":""
        })).collect();
        let info = json!({
            "vo":if self.start.madvr {"madVR"} else {"EVR"},
            "hwdec":active_decoder(&self.video),
            "ao":if self.sound.is_some() {"LAV Audio · DirectSound"} else {""},
            "fps":self.fps,"vobsub":self.subtitles.is_some()
        });
        Ok(json!({
            "path":self.start.path,"loaded":true,"error":"","time":time,"duration":self.duration,
            "pause":self.start.paused,"eof":self.eof,"speed":self.start.speed,
            "volume":self.start.volume,"mute":self.start.mute,"sub":sub,"sid":self.sid,"aid":self.aid,
            "delay":self.start.delay,"visible":self.subtitles.is_some() && self.start.visible && self.sid!="no",
            "tracks":tracks,"cuesPending":self.pending.is_some(),"looped":self.loop_b.is_some(),"loopA":self.loop_a,"loopB":self.loop_b,"directshow":info
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_preference_is_ordered_and_track_specific() {
        let track = |id: &str, kind, name: &str| Track {
            id: id.into(),
            kind,
            name: name.into(),
            external: String::new(),
            index: 0,
        };
        let list = [
            track("1", "audio", "English [eng] (aac) [default]"),
            track("2", "audio", "Chinese [chi] (aac)"),
            track("1", "sub", "Chinese [zho]"),
        ];
        assert_eq!(preferred(&list, "audio", "zh-CN,en").unwrap().id, "2");
        assert_eq!(preferred(&list, "audio", " ENG,ja").unwrap().id, "1");
        assert_eq!(preferred(&list, "sub", "en,zh").unwrap().id, "1");
        assert!(preferred(&list, "sub", "en").is_none());
        assert!(preferred(&list, "audio", "").is_none());
    }
}
