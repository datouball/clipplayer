//! Windows-only, opt-in output. The third-party filters live in a separate
//! instance of this executable. Only the renderer's child window is embedded.
mod evr;
mod filters;
mod graph;
use crate::{err, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    env,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use windows::Win32::{
    Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
    System::Com::*,
};
use windows_core::GUID;
use windows_sys::Win32::{
    System::Registry::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

fn installed(id: &GUID) -> bool {
    let key: Vec<u16> = format!("CLSID\\{{{id:?}}}\\InprocServer32\0")
        .encode_utf16()
        .collect();
    let mut value = [0u16; 1024];
    let mut size = std::mem::size_of_val(&value) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            std::ptr::null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    };
    result == 0
        && Path::new(&String::from_utf16_lossy(
            &value[..(size as usize / 2).saturating_sub(1)],
        ))
        .is_file()
}
pub fn has_subtitles() -> bool {
    installed(&filters::VOBSUB)
}
pub fn capabilities() -> Value {
    let mut gpus = Vec::new();
    if let Ok(factory) = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
        for i in 0..32 {
            let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else {
                break;
            };
            let Ok(d) = (unsafe { adapter.GetDesc1() }) else {
                continue;
            };
            if d.Flags & 2 != 0 || (d.VendorId == 0x1414 && d.DeviceId == 0x8c) {
                continue;
            }
            let n = d
                .Description
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(d.Description.len());
            let gpu = json!({"name":String::from_utf16_lossy(&d.Description[..n]),"nvidia":d.VendorId==0x10de});
            if !gpus.contains(&gpu) {
                gpus.push(gpu);
            }
        }
    }
    json!({"gpus":gpus,"splitter":installed(&filters::SOURCE),"video":installed(&filters::VIDEO),
        "audio":installed(&filters::AUDIO),"madvr":installed(&filters::MADVR),"vobsub":has_subtitles()})
}

pub struct Output {
    pub engine: String,
    pub hardware: String,
    pub vobsub: bool,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            engine: "mpv".into(),
            hardware: "system".into(),
            vobsub: true,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Launch {
    pub host: isize,
    pub parent: u32,
    pub path: String,
    pub madvr: bool,
    pub hardware: String,
    pub vobsub: bool,
    pub visible: bool,
    pub audio_languages: String,
    pub subtitle_languages: String,
    pub delay: f64,
    pub volume: f64,
    pub mute: bool,
    pub time: f64,
    pub speed: f64,
    pub paused: bool,
}

fn reply(result: &Result<Value>) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, result).map_err(err)?;
    out.write_all(b"\n").map_err(err)?;
    out.flush().map_err(err)
}

fn pump() -> Result<()> {
    let mut first = String::new();
    io::stdin().read_line(&mut first).map_err(err)?;
    let start: Launch = serde_json::from_str(&first).map_err(err)?;
    let mut graph = graph::Graph::open(start)?;
    let (tx, rx) = mpsc::sync_channel(4);
    std::thread::spawn(move || {
        for row in io::stdin()
            .lock()
            .lines()
            .map_while(std::result::Result::ok)
        {
            let Ok(command) = serde_json::from_str::<(String, String)>(&row) else {
                break;
            };
            if tx.send(command).is_err() {
                break;
            }
        }
    });
    reply(&graph.snapshot())?;
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        graph.tick()?;
        match rx.recv_timeout(Duration::from_millis(12)) {
            Ok((op, value)) => {
                if op == "quit" {
                    break;
                }
                let status = graph.action(&op, &value).and_then(|_| graph.snapshot());
                reply(&status)?;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

pub fn worker() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if let Err(e) = CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            let _ = reply(&Err(err(e)));
            return;
        }
        if let Err(error) = pump() {
            let _ = reply(&Err(error));
        }
        CoUninitialize();
    }
}

struct Client {
    child: Child,
    replies: mpsc::Receiver<Result<Value>>,
    state: Value,
}
impl Client {
    fn exchange(&mut self, command: impl Serialize, timeout: u64) -> Result<()> {
        let writer = self.child.stdin.as_mut().ok_or("滤镜进程已退出")?;
        serde_json::to_writer(&mut *writer, &command).map_err(err)?;
        writer.write_all(b"\n").map_err(err)?;
        writer.flush().map_err(err)?;
        match self.replies.recv_timeout(Duration::from_secs(timeout)) {
            Ok(value) => {
                self.state = value?;
                Ok(())
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let code = self
                    .child
                    .try_wait()
                    .ok()
                    .flatten()
                    .and_then(|status| status.code());
                Err(code.map_or_else(
                    || "DirectShow 滤镜进程已退出".to_owned(),
                    |c| format!("DirectShow 滤镜进程已退出 ({c:#x})"),
                ))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = self.child.kill();
                Err("DirectShow 滤镜响应超时".into())
            }
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        // End the graph normally first, but never wait indefinitely on an
        // unresponsive third-party renderer during file switches or shutdown.
        if let Some(mut pipe) = self.child.stdin.take() {
            let _ = pipe.write_all(b"[\"quit\",\"\"]\n");
        }
        for _ in 0..40 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Session(RefCell<Client>);
impl Session {
    pub fn open(start: &Launch) -> Result<Self> {
        let mut child = Command::new(env::current_exe().map_err(err)?)
            .arg("--directshow-worker")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(err)?;
        let output = child.stdout.take().ok_or("无法启动滤镜进程")?;
        let (tx, replies) = mpsc::channel();
        std::thread::spawn(move || {
            for row in BufReader::new(output)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Ok(value) = serde_json::from_str::<Result<Value>>(&row) {
                    if tx.send(value).is_err() {
                        break;
                    }
                }
            }
        });
        let mut client = Client {
            child,
            replies,
            state: Value::Null,
        };
        client.exchange(start, 12)?;
        Ok(Self(RefCell::new(client)))
    }
    pub fn action(&self, op: &str, value: &str) -> Result<()> {
        self.0.borrow_mut().exchange((op, value), 4)
    }
    pub fn state(&self) -> Value {
        self.0.borrow().state.clone()
    }
    pub fn prop(&self, key: &str) -> Option<String> {
        let data = self.0.borrow();
        let state = &data.state;
        let value = match key {
            "time-pos" => &state["time"],
            "duration" | "pause" | "speed" | "volume" | "mute" | "aid" | "sid" => &state[key],
            "sub-text" => &state["sub"],
            "sub-delay" => &state["delay"],
            "sub-visibility" => &state["visible"],
            "eof-reached" => &state["eof"],
            "ab-loop-a" => &state["loopA"],
            "ab-loop-b" => &state["loopB"],
            "container-fps" => &state["directshow"]["fps"],
            "seeking" => return Some("no".into()),
            _ => return None,
        };
        Some(match value {
            Value::Bool(true) => "yes".into(),
            Value::Bool(false) | Value::Null => "no".into(),
            Value::String(v) => v.clone(),
            v => v.to_string(),
        })
    }
}
