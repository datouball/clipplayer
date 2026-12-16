use crate::{err, media, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Seek},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

#[tauri::command]
pub async fn movie_preview(path: PathBuf, cover: bool) -> Result<Value> {
    let guard = DECODERS.acquire().await.map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        preview(&path, cover)
    })
    .await
    .map_err(err)?
}

fn duration(log: &str) -> Option<f64> {
    let time = log.lines().find_map(|l| l.strip_prefix("  Duration: "))?;
    let mut parts = time.split(',').next()?.split(':');
    let h = parts.next()?.parse::<u32>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let s = parts.next()?.parse::<f64>().ok()?;
    let seconds = h as f64 * 3600. + m as f64 * 60. + s;
    (seconds.is_finite() && seconds > 0.).then_some(seconds)
}

pub(crate) fn preview(path: &Path, cover: bool) -> Result<Value> {
    if !path.is_absolute() || !path.is_file() {
        return Err("找不到影片文件".into());
    }
    let bytes = fs::metadata(path).map_err(err)?.len();
    let mut info = json!({"bytes":bytes});
    // Read the container header with the FFmpeg already shipped with the app.
    // Using files instead of pipes avoids blocking on large metadata or a full stderr buffer.
    for offset in ["1", "0"] {
        let mut log = tempfile::tempfile().map_err(err)?;
        let mut jpg = tempfile::tempfile().map_err(err)?;
        let mut cmd = media::program("ffmpeg");
        cmd.args([
            "-hide_banner",
            "-nostats",
            "-nostdin",
            "-threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
        ]);
        if cover {
            cmd.args(["-ss", offset]);
        }
        cmd.arg("-i").arg(path);
        if cover {
            cmd.args([
                "-map",
                "0:v:0",
                "-an",
                "-sn",
                "-frames:v",
                "1",
                "-vf",
                "scale=360:204:force_original_aspect_ratio=decrease",
                "-threads",
                "1",
                "-q:v",
                "5",
                "-c:v",
                "mjpeg",
                "-f",
                "image2pipe",
                "pipe:1",
            ]);
        }
        let mut child = cmd
            .stderr(log.try_clone().map_err(err)?)
            .stdout(jpg.try_clone().map_err(err)?)
            .spawn()
            .map_err(err)?;
        let start = Instant::now();
        while child.try_wait().map_err(err)?.is_none() {
            if start.elapsed() > Duration::from_secs(8) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(info);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        log.rewind().map_err(err)?;
        let mut text = Vec::new();
        log.take(128 * 1024).read_to_end(&mut text).map_err(err)?;
        let text = String::from_utf8_lossy(&text);
        info["duration"] = json!(duration(&text));
        if !cover || !text.contains("Video:") {
            break;
        }
        jpg.rewind().map_err(err)?;
        let mut data = Vec::new();
        jpg.take(512 * 1024).read_to_end(&mut data).map_err(err)?;
        if data.starts_with(&[0xff, 0xd8]) && data.ends_with(&[0xff, 0xd9]) {
            info["image"] = json!(format!("data:image/jpeg;base64,{}", STANDARD.encode(data)));
            break;
        }
    }
    Ok(info)
}

#[tauri::command]
pub fn reveal_movie(path: PathBuf) -> Result<()> {
    if !path.is_absolute() || !path.is_file() {
        return Err("找不到影片文件".into());
    }
    #[cfg(windows)]
    media::program("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()
        .map_err(err)?;
    #[cfg(target_os = "macos")]
    media::program("open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_duration_and_unknown_length() {
        assert_eq!(duration("  Duration: 01:02:03.45, start: 0"), Some(3723.45));
        assert_eq!(duration("  Duration: N/A"), None);
        assert!(preview(Path::new("relative.mkv"), true).is_err());
    }

    #[test]
    #[ignore = "needs FFmpeg"]
    fn playlist_detail_and_real_jpeg() {
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("sample/Dusk.mkv");
        for cover in [false, true] {
            let info = preview(&sample, cover).unwrap();
            assert!(info["duration"].as_f64().unwrap() > 10.);
            assert_eq!(info["bytes"], fs::metadata(&sample).unwrap().len());
            if cover {
                let data = STANDARD
                    .decode(info["image"].as_str().unwrap().split_once(',').unwrap().1)
                    .unwrap();
                assert_eq!(image::load_from_memory(&data).unwrap().width(), 360);
            } else {
                assert!(info["image"].is_null());
            }
        }
    }
}
