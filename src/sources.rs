use crate::{err, media, Result, Shared};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[tauri::command]
pub async fn dvd_files(root: PathBuf, title: u8) -> Result<Vec<PathBuf>> {
    tauri::async_runtime::spawn_blocking(move || dvd(root, title))
        .await
        .map_err(err)?
}
fn dvd(root: PathBuf, title: u8) -> Result<Vec<PathBuf>> {
    let dir = root.join("VIDEO_TS");
    let dir = if dir.is_dir() { dir } else { root };
    let mut groups = BTreeMap::<u8, (u64, Vec<PathBuf>)>::new();
    for item in fs::read_dir(dir).map_err(err)?.flatten() {
        let upper = item.file_name().to_string_lossy().to_ascii_uppercase();
        let Some(stem) = upper
            .strip_prefix("VTS_")
            .and_then(|v| v.strip_suffix(".VOB"))
        else {
            continue;
        };
        let Some((group, num)) = stem.split_once('_') else {
            continue;
        };
        let (Ok(id), Ok(part)) = (group.parse::<u8>(), num.parse::<u8>()) else {
            continue;
        };
        if id == 0 || part == 0 || (title != 0 && id != title) || !item.path().is_file() {
            continue;
        }
        let entry = groups.entry(id).or_default();
        entry.0 += item.metadata().map_err(err)?.len();
        entry.1.push(item.path());
    }
    let (_, mut files) = groups
        .into_values()
        .max_by_key(|(size, _)| *size)
        .ok_or("未找到对应的 VTS 分段，请选择未加密的 VIDEO_TS 目录")?;
    files.sort();
    Ok(files)
}

fn devices() -> Result<Vec<Value>> {
    if !cfg!(windows) {
        return Err("设备采集仅适用于 Windows".into());
    }
    let output = media::program("ffmpeg")
        .args([
            "-hide_banner",
            "-list_devices",
            "true",
            "-f",
            "dshow",
            "-i",
            "dummy",
        ])
        .output()
        .map_err(err)?;
    let mut result = Vec::new();
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        if let Some((_, tail)) = line.split_once('"') {
            if let Some((name, kind)) = tail.rsplit_once('"') {
                let kind = kind.trim();
                if matches!(kind, "(audio)" | "(video)") {
                    result.push(json!({"name":name,"kind":&kind[1..6]}))
                }
            }
        }
    }
    Ok(result)
}
#[tauri::command]
pub async fn capture_devices() -> Result<Vec<Value>> {
    tauri::async_runtime::spawn_blocking(devices)
        .await
        .map_err(err)?
}
use std::{
    io::Write,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Default)]
pub struct Capture(Mutex<Option<Arc<AtomicBool>>>);
#[tauri::command]
pub fn stop_capture(capture: tauri::State<Capture>) -> Result<()> {
    if let Some(stop) = crate::lock(&capture.0)?.as_ref() {
        stop.store(true, Ordering::Release);
    }
    Ok(())
}
#[tauri::command]
pub async fn record_device(
    capture: tauri::State<'_, Capture>,
    state: Shared<'_>,
    video: String,
    audio: String,
    seconds: u16,
) -> Result<String> {
    let db = state.vault()?;
    let dir = crate::lock(&db)?.root.join("captures");
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut current = crate::lock(&capture.0)?;
        if current.is_some() {
            return Err("设备正在录制".into());
        }
        *current = Some(stop.clone());
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        let list = devices()?;
        if stop.load(Ordering::Acquire) {
            return Err("已取消采集".into());
        }
        let valid =
            |kind: &str, name: &str| list.iter().any(|v| v["kind"] == kind && v["name"] == name);
        if !valid("video", &video)
            || (!audio.is_empty() && !valid("audio", &audio))
            || !(1..=120).contains(&seconds)
        {
            return Err("请选择可用的视频设备，采集时长为 1 至 120 秒".into());
        }
        fs::create_dir_all(&dir).map_err(err)?;
        let path = dir.join(format!(
            "{}.mkv",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%9f")
        ));
        let mut input = format!("video={video}");
        if !audio.is_empty() {
            input.push_str(&format!(":audio={audio}"))
        }
        let mut cmd = media::program("ffmpeg");
        cmd.args([
            "-stdin",
            "-n",
            "-v",
            "error",
            "-f",
            "dshow",
            "-i",
            &input,
            "-t",
            &seconds.to_string(),
            "-c:v",
            "mpeg4",
            "-q:v",
            "4",
            "-c:a",
            "aac",
        ])
        .arg(&path);
        let mut child = cmd.stdin(Stdio::piped()).spawn().map_err(err)?;
        let mut deadline =
            std::time::Instant::now() + std::time::Duration::from_secs(seconds as u64 + 12);
        loop {
            if let Some(status) = child.try_wait().map_err(err)? {
                if status.success() && path.is_file() {
                    return Ok(path.display().to_string());
                }
                return Err("采集失败，请检查设备权限或占用情况".into());
            }
            if stop.load(Ordering::Acquire) {
                if let Some(mut input) = child.stdin.take() {
                    let _ = input.write_all(b"q\n");
                    deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
                }
            }
            if std::time::Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err("设备响应超时，已停止采集".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    })
    .await
    .map_err(err);
    *crate::lock(&capture.0)? = None;
    result?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dvd_ignores_menus_and_orders_largest_set() {
        let dir = std::env::temp_dir()
            .join(format!("clipplayer-dvd-{}", std::process::id()))
            .join("VIDEO_TS");
        fs::create_dir_all(&dir).unwrap();
        for name in [
            "VTS_02_2.VOB",
            "VTS_02_1.VOB",
            "VTS_01_1.VOB",
            "VTS_01_0.VOB",
        ] {
            fs::write(dir.join(name), [1]).unwrap();
        }
        assert_eq!(
            dvd(dir.parent().unwrap().into(), 0).unwrap(),
            [dir.join("VTS_02_1.VOB"), dir.join("VTS_02_2.VOB")]
        );
        assert_eq!(dvd(dir.clone(), 1).unwrap(), [dir.join("VTS_01_1.VOB")]);
        assert!(dvd(dir.clone(), 3).is_err());
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}
