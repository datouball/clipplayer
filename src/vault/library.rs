use super::*;
use crate::{lock, Shared};
use std::io::Write;
use zip::{write::SimpleFileOptions, ZipWriter};

impl Vault {
    // Only the Markdown moves. Images and clips may be referenced by another note,
    // and leaving them in place makes a restore lossless even during background capture.
    fn trash(&mut self, id: &str, rev: &str) -> Result<()> {
        let n = self.read(id)?;
        if n.rev != rev {
            return Err("笔记已更新，请重新选择后删除".into());
        }
        let file = self.file(id)?;
        let dir = file.parent().unwrap().join(".trash");
        fs::create_dir_all(&dir).map_err(err)?;
        if !dir.symlink_metadata().map_err(err)?.is_dir() {
            return Err("回收站目录无效".into());
        }
        let target = dir.join(file.file_name().unwrap());
        if target.try_exists().map_err(err)? {
            return Err("回收站里已有同名笔记".into());
        }
        let tx = self.db.transaction().map_err(err)?;
        tx.execute("DELETE FROM clips WHERE id=?", [id])
            .map_err(err)?;
        fs::rename(&file, &target).map_err(err)?;
        tx.commit().map_err(|e| {
            let _ = fs::rename(&target, &file);
            err(e)
        })
    }

    fn deleted(&self) -> Result<Vec<(PathBuf, Note)>> {
        let mut found = Vec::new();
        for d in fs::read_dir(self.root.join("shows")).map_err(err)? {
            let d = d.map_err(err)?;
            if !d.file_type().map_err(err)?.is_dir() {
                continue;
            }
            let dir = d.path().join(".trash");
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                continue;
            }
            for f in fs::read_dir(dir).map_err(err)? {
                let f = f.map_err(err)?;
                if !f.file_type().map_err(err)?.is_file()
                    || f.path().extension().is_none_or(|x| x != "md")
                {
                    continue;
                }
                if let Ok(note) = fs::read_to_string(f.path())
                    .map_err(err)
                    .and_then(|s| Note::decode(&s))
                {
                    found.push((f.path(), note));
                }
            }
        }
        found.sort_by(|a, b| b.1.meta.created_at.cmp(&a.1.meta.created_at));
        Ok(found)
    }

    fn restore(&mut self, id: &str, rev: &str) -> Result<()> {
        let (source, n) = self
            .deleted()?
            .into_iter()
            .find(|(_, n)| n.meta.id == id && n.rev == rev)
            .ok_or("回收站内容已变更，请刷新")?;
        let file = source
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join(source.file_name().unwrap());
        if file.try_exists().map_err(err)? {
            return Err("原位置已有同名文件，未覆盖".into());
        }
        let tx = self.db.transaction().map_err(err)?;
        Self::index(&tx, &file, &n, false)?;
        fs::rename(&source, &file).map_err(err)?;
        tx.commit().map_err(|e| {
            let _ = fs::rename(&file, &source);
            err(e)
        })
    }

    fn export_note(&self, id: &str, bundle: bool) -> Result<PathBuf> {
        let n = self.read(id)?;
        let dir = self.root.join("exports");
        fs::create_dir_all(&dir).map_err(err)?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S-%9f");
        let file = self.file(id)?;
        let path = dir.join(format!(
            "{}-{}-{}.{}",
            safe_name(&n.meta.media_title),
            n.meta.timestamp_ms,
            stamp,
            if bundle { "zip" } else { "md" }
        ));
        let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
        if bundle {
            let mut zip = ZipWriter::new(tmp.as_file_mut());
            let options = SimpleFileOptions::default();
            zip.start_file(file.file_name().unwrap().to_string_lossy(), options)
                .map_err(err)?;
            zip.write_all(&fs::read(&file).map_err(err)?).map_err(err)?;
            for rel in [
                &n.meta.frame_image,
                &n.meta.audio_clip,
                &format!("assets/{id}_card.png"),
            ] {
                if rel.is_empty() {
                    continue;
                }
                let target = self.asset(id, rel)?;
                if target.symlink_metadata().is_ok_and(|m| m.is_file()) {
                    zip.start_file(rel.as_str(), options).map_err(err)?;
                    std::io::copy(&mut fs::File::open(target).map_err(err)?, &mut zip)
                        .map_err(err)?;
                }
            }
            zip.finish().map_err(err)?;
        } else {
            tmp.write_all(&fs::read(&file).map_err(err)?).map_err(err)?;
        }
        tmp.persist_noclobber(&path).map_err(err)?;
        Ok(path)
    }
}

#[tauri::command]
pub async fn trash_note(state: Shared<'_>, id: String, rev: String) -> Result<()> {
    let room = lock(&state.room)?;
    if room.as_ref().is_some_and(|live| live.shared(&id)) {
        return Err("这条笔记正在共看中同步，请在退出共看后删除".into());
    }
    let db = state.vault()?;
    let mut v = lock(&db)?;
    v.trash(&id, &rev)
}
#[tauri::command]
pub async fn deleted_notes(state: Shared<'_>) -> Result<Vec<Note>> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(lock(&db)?.deleted()?.into_iter().map(|(_, n)| n).collect())
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn restore_note(state: Shared<'_>, id: String, rev: String) -> Result<()> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || lock(&db)?.restore(&id, &rev))
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn export_note(state: Shared<'_>, id: String, bundle: bool) -> Result<PathBuf> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || lock(&db)?.export_note(&id, bundle))
        .await
        .map_err(err)?
}

#[tauri::command]
pub fn reveal_note(state: Shared<'_>, id: String) -> Result<()> {
    let db = state.vault()?;
    let path = lock(&db)?.file(&id)?;
    crate::playlist::reveal_movie(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_restore_and_portable_export() {
        let tmp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(tmp.path().to_path_buf()).unwrap();
        let n = v
            .save(Note {
                meta: Meta {
                    id: "test".into(),
                    media_title: "剧集".into(),
                    frame_image: "assets/test.jpg".into(),
                    ..Default::default()
                },
                quote: "本地测试".into(),
                ..Default::default()
            })
            .unwrap();
        let file = v.file("test").unwrap();
        let asset = v.asset("test", "assets/test.jpg").unwrap();
        fs::write(&asset, b"still").unwrap();
        assert_eq!(
            fs::read(v.export_note("test", false).unwrap()).unwrap(),
            fs::read(&file).unwrap()
        );
        let zip =
            zip::ZipArchive::new(fs::File::open(v.export_note("test", true).unwrap()).unwrap())
                .unwrap();
        assert_eq!(zip.len(), 2);
        assert!(zip.file_names().any(|name| name == "assets/test.jpg"));
        assert!(v.trash("test", "obsolete").is_err());
        v.trash("test", &n.rev).unwrap();
        assert!(!file.exists() && asset.exists());
        assert!(v.read("test").is_err());
        v.rebuild().unwrap();
        assert_eq!(v.deleted().unwrap()[0].1.quote, n.quote);
        assert!(v.list(&json!({})).unwrap().is_empty());
        fs::write(&file, b"external").unwrap();
        assert!(v.restore("test", &n.rev).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"external");
        fs::remove_file(&file).unwrap();
        v.restore("test", &n.rev).unwrap();
        assert_eq!(v.read("test").unwrap().rev, n.rev);
        assert!(v.deleted().unwrap().is_empty());
    }
}
