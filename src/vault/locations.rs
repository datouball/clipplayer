//! Note files stay next to their own assets. External locations are explicitly
//! registered, so rebuilding the cache never scans an entire media library.
use super::*;
use crate::{lock, room, Shared};
use std::collections::{BTreeSet, HashMap};

const REGISTRY: &str = "locations.json";
const MANIFEST: &str = "clipplayer.json";

fn ordinary_dir(p: &Path) -> bool {
    p.is_absolute()
        && p.symlink_metadata().is_ok_and(|m| m.is_dir())
        && !p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
}

fn is_bundle(p: &Path) -> bool {
    p.extension().is_some_and(|x| x == "clipplayer") && ordinary_dir(p)
}

pub(super) fn read_registry(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let file = root.join(REGISTRY);
    if !file.try_exists().map_err(err)? {
        return Ok(BTreeSet::new());
    }
    let mut dirs: BTreeSet<PathBuf> = serde_json::from_slice(&fs::read(file).map_err(err)?)
        .map_err(|_| "笔记位置记录 locations.json 无法读取，请检查文件")?;
    dirs.retain(|p| {
        p.is_absolute()
            && p.extension().is_some_and(|s| s == "clipplayer")
            && !p
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
    });
    Ok(dirs)
}

#[derive(Serialize, Deserialize)]
struct Source {
    name: String,
    fingerprint: String,
    bytes: u64,
}

impl Source {
    fn from_meta(m: &Meta) -> Self {
        Self {
            name: basename(&m.media_path),
            fingerprint: m.media_fingerprint.clone(),
            bytes: m.media_bytes,
        }
    }
    fn read(dir: &Path) -> Option<Self> {
        if !is_bundle(dir) {
            return None;
        }
        let file = dir.join(MANIFEST);
        let md = file.symlink_metadata().ok()?;
        if !md.is_file() || md.len() > 8192 {
            return None;
        }
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }
    fn matches(&self, path: &Path, hash: &str) -> bool {
        (self.fingerprint.is_empty()
            && self
                .name
                .eq_ignore_ascii_case(&basename(&path.to_string_lossy())))
            || (!hash.is_empty() && self.fingerprint == hash)
    }

    // A Markdown note may be the first thing opened after a folder move.
    // Look only beside its bundle and never guess between identical copies.
    fn local_movie(&self, parent: &Path) -> Option<PathBuf> {
        if self.fingerprint.is_empty() {
            return None;
        }
        let expected = parent.join(basename(&self.name));
        let matches = |p: &Path| fingerprint(p).as_deref() == Some(&self.fingerprint);
        if matches(&expected) {
            return Some(expected);
        }
        let mut candidates = fs::read_dir(parent)
            .ok()?
            .flatten()
            .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
            .filter(|f| f.metadata().is_ok_and(|m| m.len() == self.bytes))
            .map(|f| f.path())
            .filter(|p| matches(p));
        let only = candidates.next()?;
        candidates.next().is_none().then_some(only)
    }
}

fn basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into()
}

fn fingerprint(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    room::fingerprint(path.to_str()?)
        .ok()
        .map(|b| blake3::Hash::from(b).to_hex().to_string())
}

fn sidecar(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".clipplayer");
    path.with_file_name(name)
}

// A path can be reused for a different episode. Never transfer all notes
// with that path when only one of the recorded fingerprints was matched.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Movie {
    path: String,
    fingerprint: String,
}

impl Movie {
    fn matches(&self, m: &Meta) -> bool {
        m.media_path == self.path && m.media_fingerprint == self.fingerprint
    }

    fn progress_key(&self) -> String {
        // Same key as episodeKey in reports.js. Older histories use bare paths.
        if self.fingerprint.is_empty() {
            self.path.clone()
        } else {
            json!([self.path, self.fingerprint]).to_string()
        }
    }
}

fn beside_movie(path: &Path, hash: &str) -> Vec<PathBuf> {
    let preferred = sidecar(path);
    if preferred.exists() || hash.is_empty() {
        return vec![preferred];
    }
    // If just the movie was renamed, its folder can still carry the old
    // name. Find it on later launches too, after its manifest was updated.
    let Some(parent) = path.parent() else {
        return vec![];
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return vec![];
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|dir| {
            Source::read(dir).is_some_and(|src| {
                let original = parent.join(basename(&src.name));
                src.fingerprint == hash && (original == path || !original.is_file())
            })
        })
        .collect()
}

impl Vault {
    pub(super) fn note_dirs(&self) -> Result<BTreeSet<PathBuf>> {
        let mut dirs = BTreeSet::new();
        for entry in fs::read_dir(self.root.join("shows")).map_err(err)? {
            let entry = entry.map_err(err)?;
            if entry.file_type().map_err(err)?.is_dir() {
                dirs.insert(entry.path());
            }
        }
        dirs.extend(
            self.locations
                .borrow()
                .iter()
                .filter(|dir| is_bundle(dir))
                .cloned(),
        );
        Ok(dirs)
    }

    fn register(&self, dir: &Path) -> Result<()> {
        if !is_bundle(dir) {
            return Err("笔记文件夹不可用".into());
        }
        let mut dirs = self.locations.borrow_mut();
        if !dirs.contains(dir) {
            let mut next = dirs.clone();
            // After a whole directory was moved, a note still records the
            // previous video path. Retire exactly that offline sidecar.
            if let Some(src) = Source::read(dir) {
                if let Ok(files) = fs::read_dir(dir) {
                    for f in files.flatten().filter(|f| {
                        f.path().extension().is_some_and(|e| e == "md")
                            && f.file_type().is_ok_and(|t| t.is_file())
                    }) {
                        let Ok(n) = fs::read_to_string(f.path())
                            .map_err(err)
                            .and_then(|s| Note::decode(&s))
                        else {
                            continue;
                        };
                        if n.meta.media_fingerprint != src.fingerprint {
                            continue;
                        }
                        let old_path = Path::new(&n.meta.media_path);
                        if old_path.file_name().is_some() {
                            let old = sidecar(old_path);
                            if next.contains(&old) && !old.exists() {
                                next.remove(&old);
                            }
                        }
                        break;
                    }
                }
            }
            next.insert(dir.to_owned());
            write(
                &self.root.join(REGISTRY),
                &serde_json::to_vec_pretty(&next).map_err(err)?,
            )?;
            *dirs = next;
        }
        Ok(())
    }

    fn destination(&self, m: &mut Meta, location: &str, custom: &str) -> Result<PathBuf> {
        if location == "vault" || location.is_empty() {
            return Ok(self.root.join("shows").join(safe_name(&m.media_title)));
        }
        if m.media_fingerprint.is_empty() {
            m.identify()
        }
        let path = Path::new(&m.media_path);
        if location == "video" && !path.is_file() {
            return Err("先重新定位视频，再保存到视频旁边".into());
        }
        let dir = match location {
            "video" => {
                let found = beside_movie(path, &m.media_fingerprint);
                if found.len() == 1 {
                    found.into_iter().next().unwrap()
                } else {
                    sidecar(path)
                }
            }
            "custom" => {
                let base = Path::new(custom);
                if !ordinary_dir(base) {
                    return Err("请在「笔记与学习」选择一个可用的自定义文件夹".into());
                }
                let suffix = if m.media_fingerprint.is_empty() {
                    revision(&m.media_path)
                } else {
                    m.media_fingerprint.chars().take(12).collect()
                };
                base.join(format!("{}-{suffix}.clipplayer", safe_name(&m.media_title)))
            }
            _ => return Err("未知的笔记保存位置".into()),
        };
        if dir.try_exists().map_err(err)? {
            let info =
                Source::read(&dir).ok_or("同名文件夹不是 Clipplayer 创建的，请选择其他保存位置")?;
            if !info.matches(path, &m.media_fingerprint) {
                return Err("同名笔记文件夹属于另一份视频，请检查影片或选择其他保存位置".into());
            }
        } else {
            fs::create_dir(&dir)
                .map_err(|e| format!("无法创建笔记文件夹，请检查写入权限或更换保存位置。{e}"))?;
            write(
                &dir.join(MANIFEST),
                &serde_json::to_vec_pretty(&Source::from_meta(m)).map_err(err)?,
            )?;
        }
        self.register(&dir)?;
        Ok(dir)
    }

    pub(super) fn note_destination(&self, m: &mut Meta) -> Result<PathBuf> {
        let pref = |k: &str| {
            self.config
                .prefs
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        self.destination(m, pref("noteLocation"), pref("noteFolder"))
    }

    fn relocate(&self, id: &str, rev: &str, location: &str, folder: &str) -> Result<PathBuf> {
        let mut n = self.read(id)?;
        if n.rev != rev {
            return Err("笔记已更新，请重新选择后移动".into());
        }
        let old = self.file(id)?;
        let dir = self.destination(&mut n.meta, location, folder)?;
        if old.parent() == Some(&dir) {
            return Ok(dir);
        }
        let target = dir.join(old.file_name().unwrap());
        let assets = dir.join("assets");
        fs::create_dir_all(&assets).map_err(err)?;
        if !ordinary_dir(&assets) || target.try_exists().map_err(err)? {
            return Err("目标已有同名笔记或素材目录无效".into());
        }
        for rel in [
            &n.meta.frame_image,
            &n.meta.audio_clip,
            &n.meta.context_clip,
            &format!("assets/{id}_card.png"),
        ] {
            if rel.is_empty() {
                continue;
            }
            let file = self.asset(id, rel)?;
            if !file.is_file() {
                if rel.ends_with("_card.png") {
                    continue;
                }
                return Err(format!("找不到素材 {rel}，未移动笔记"));
            }
            copy_asset(&file, &dir.join(rel))?;
        }
        let raw = n.encode()?;
        write_new(&target, raw.as_bytes())?;
        if self.read(id)?.rev != rev {
            let _ = fs::remove_file(target);
            return Err("原笔记已变更，移动已取消".into());
        }
        let backup = old.with_extension(format!(
            "{}.bak",
            Local::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        if let Err(e) = fs::rename(&old, &backup) {
            let _ = fs::remove_file(target);
            return Err(err(e));
        }
        n.rev = revision(&raw);
        if let Err(e) = Self::index(&self.db, &target, &n, true) {
            let _ = fs::rename(backup, old);
            let _ = fs::remove_file(target);
            return Err(e);
        }
        Ok(dir)
    }

    // FFmpeg runs without holding the notebook lock. A user can move the
    // note while the clip is being encoded. Attach it in its current folder.
    pub fn finish_recording(&self, id: &str, rel: &str, original: &Path) -> Result<()> {
        let dest = self.asset(id, rel)?;
        if original != dest {
            copy_asset(original, &dest)?;
        }
        Ok(())
    }
}

fn copy_asset(file: &Path, dest: &Path) -> Result<()> {
    let bytes = fs::read(file).map_err(err)?;
    if dest.try_exists().map_err(err)? {
        if !dest.symlink_metadata().map_err(err)?.is_file() || fs::read(dest).map_err(err)? != bytes
        {
            return Err(format!("目标有不同的同名素材 {}，未覆盖", dest.display()));
        }
        return Ok(());
    }
    write_new(dest, &bytes)
}

fn write_new(file: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut tmp =
        tempfile::NamedTempFile::new_in(file.parent().ok_or("未知目标目录")?).map_err(err)?;
    tmp.write_all(data).map_err(err)?;
    tmp.persist_noclobber(file).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub async fn store_note_at(
    state: Shared<'_>,
    id: String,
    rev: String,
    location: String,
    folder: String,
) -> Result<PathBuf> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || lock(&db)?.relocate(&id, &rev, &location, &folder))
        .await
        .map_err(err)?
}

fn same_file(path: &str, meta: &Meta) -> bool {
    let file = Path::new(path);
    file.is_file()
        && (meta.media_fingerprint.is_empty()
            || (file.metadata().is_ok_and(|m| m.len() == meta.media_bytes)
                && fingerprint(file).as_deref() == Some(&meta.media_fingerprint)))
}

fn change_source(n: &mut Note, path: &Path, hash: &str, bytes: u64, duration: u64) {
    let m = &mut n.meta;
    for sub in [&mut m.subtitle_file, &mut m.secondary_file] {
        if !sub.is_empty() && !Path::new(sub).is_file() {
            if let Some(name) = Path::new(sub).file_name() {
                let neighbor = path.with_file_name(name);
                if neighbor.is_file() {
                    *sub = neighbor.to_string_lossy().into()
                }
            }
        }
    }
    m.media_path = path.to_string_lossy().into();
    m.media_title = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into();
    m.media_fingerprint = hash.into();
    m.media_bytes = bytes;
    if duration > 0 {
        m.media_duration_ms = duration
    }
}

impl Vault {
    // Validate all revisions before replacing any file for this episode.
    // Restore already written files and index entries if a later write fails.
    fn relink(
        &self,
        old: &Movie,
        new: &Path,
        hash: &str,
        duration: u64,
        expected_count: Option<usize>,
    ) -> Result<usize> {
        let bytes = new.metadata().map_err(err)?.len();
        let entries = self
            .list(&json!({"path":old.path}))?
            .into_iter()
            .filter(|n| old.matches(&n.meta))
            .collect::<Vec<_>>();
        if entries.is_empty() {
            return Err("原影片没有可更新的笔记".into());
        }
        if expected_count.is_some_and(|n| n != entries.len()) {
            return Err("笔记数量已变化，请重新查找匹配".into());
        }
        let target = Movie {
            path: new.to_string_lossy().into(),
            fingerprint: hash.into(),
        };
        let old_key = old.progress_key();
        let new_key = target.progress_key();
        let mut manifests = BTreeMap::new();
        let mut changed = vec![];
        for n in entries {
            if expected_count.is_none() && n.meta.media_fingerprint != hash {
                return Err("影片指纹不一致，请手动确认".into());
            }
            let file = self.file(&n.meta.id)?;
            let raw = fs::read_to_string(&file).map_err(err)?;
            if revision(&raw) != n.rev {
                return Err("笔记被外部修改，请先重建索引".into());
            }
            let mut next = n.clone();
            change_source(&mut next, new, hash, bytes, duration);
            let dir = file.parent().unwrap();
            if is_bundle(dir) {
                let manifest = dir.join(MANIFEST);
                if let std::collections::btree_map::Entry::Vacant(slot) = manifests.entry(manifest)
                {
                    Source::read(dir)
                        .ok_or("笔记文件夹的关联信息不可用，请检查 clipplayer.json")?;
                    let original = fs::read(slot.key()).map_err(err)?;
                    let updated =
                        serde_json::to_vec_pretty(&Source::from_meta(&next.meta)).map_err(err)?;
                    slot.insert((original, updated));
                }
            }
            changed.push((file, raw, n, next));
        }
        let count = changed.len();
        let mut attempted = 0;
        let mut written = 0;
        let mut commit = || -> Result<()> {
            for (_, _, _, next) in &changed {
                attempted += 1;
                self.save(next.clone())?;
            }
            for (file, (_, updated)) in &manifests {
                write(file, updated)?;
                written += 1;
            }
            if old_key != new_key {
                self.move_progress(&old_key, &new_key)?
            }
            Ok(())
        };
        if let Err(e) = commit() {
            for (file, (raw, updated)) in manifests.iter().take(written) {
                if fs::read(file).is_ok_and(|data| data == *updated) {
                    write(file, raw)?;
                }
            }
            for (file, raw, n, next) in &changed[..attempted] {
                if fs::read_to_string(file).ok() == next.encode().ok() {
                    write(file, raw.as_bytes())?;
                    Self::index(&self.db, file, n, true)?;
                }
            }
            return Err(e);
        }
        Ok(count)
    }

    fn associate(&mut self, path: &Path, hash: &str) -> Result<Value> {
        let filename = path.to_string_lossy();
        let mut found = 0;
        let mut bundles = beside_movie(path, hash);
        if let Some(base) = self
            .config
            .prefs
            .get("noteFolder")
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
        {
            let title = safe_name(&path.file_stem().unwrap_or_default().to_string_lossy());
            bundles.push(Path::new(base).join(format!("{}-{}.clipplayer", title, &hash[..12])));
        }
        let mut conflict = false;
        let mut opened = BTreeSet::new();
        for dir in bundles {
            let Some(src) = Source::read(&dir) else {
                continue;
            };
            if !src.matches(path, hash) {
                conflict = true;
                continue;
            }
            self.register(&dir)?;
            opened.insert(dir);
            found += 1;
        }
        if found > 0 {
            self.rebuild()?;
        }
        let mut st=self.db.prepare("SELECT DISTINCT media FROM clips WHERE json_extract(data,'$.media_fingerprint')=? AND media!=?").map_err(err)?;
        let paths = st
            .query_map(params![hash, filename], |r| r.get::<_, String>(0))
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?;
        drop(st);
        let mut previous = Vec::new();
        for old in paths {
            let previous_file = Path::new(&old);
            let missing = !previous_file.is_file()
                || old.eq_ignore_ascii_case(&filename)
                || fingerprint(previous_file).is_some_and(|s| s != hash);
            // A freshly opened sidecar may have been copied with the video
            // while the original disk is still mounted.
            let copied = !missing
                && !opened.is_empty()
                && self
                    .list(&json!({"path":old}))?
                    .iter()
                    .filter(|n| n.meta.media_fingerprint == hash)
                    .all(|n| {
                        self.file(&n.meta.id)
                            .is_ok_and(|f| f.parent().is_some_and(|dir| opened.contains(dir)))
                    });
            if missing || copied {
                previous.push(old)
            }
        }
        let mut fixed = 0;
        if previous.len() == 1 {
            let old = Movie {
                path: previous[0].clone(),
                fingerprint: hash.to_owned(),
            };
            fixed = self.relink(&old, path, hash, 0, None)?;
        }
        let mismatched = self
            .list(&json!({"path":filename}))?
            .into_iter()
            .filter(|n| !n.meta.media_fingerprint.is_empty() && n.meta.media_fingerprint != hash)
            .count();
        Ok(
            json!({"folders":found,"fixed":fixed,"conflict":conflict || mismatched>0,"ambiguous":previous.len()>1,"hash":hash}),
        )
    }
}

pub fn check_destination(c: &Config) -> Result<()> {
    if c.prefs["noteLocation"] == "custom"
        && !ordinary_dir(Path::new(
            c.prefs["noteFolder"].as_str().unwrap_or_default(),
        ))
    {
        return Err("自选笔记文件夹不可用，请在「笔记与学习」中选择已有文件夹".into());
    }
    Ok(())
}

pub fn require_source(n: &Note) -> Result<()> {
    if !same_file(&n.meta.media_path, &n.meta) {
        return Err("找不到对应原片，请从「笔记本 → 检查资源与重新关联」重新定位".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn associate_video(state: Shared<'_>, path: PathBuf) -> Result<Value> {
    let db = state.vault()?;
    if Path::new(&lock(&state.player)?.path) != path {
        return Err("影片已切换".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let hash = fingerprint(&path).ok_or("无法读取影片指纹")?;
        lock(&db)?.associate(&path, &hash)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn note_target(state: Shared<'_>, id: String) -> Result<Option<String>> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let n = lock(&db)?.read(&id)?;
        let m = n.meta;
        Ok(same_file(&m.media_path, &m).then_some(m.media_path))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn open_markdown(state: Shared<'_>, path: PathBuf) -> Result<Note> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut v = lock(&db)?;
        let dir = path.parent().ok_or("无效的笔记位置")?;
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("md"))
            || !path.symlink_metadata().is_ok_and(|m| m.is_file())
        {
            return Err("请选择 Clipplayer Markdown 笔记".into());
        }
        let n = Note::decode(&fs::read_to_string(&path).map_err(err)?)?;
        if let Some(src) = Source::read(dir) {
            v.register(dir)?;
            v.rebuild()?;
            let parent = dir.parent().ok_or("无效的笔记位置")?;
            if src.fingerprint == n.meta.media_fingerprint {
                if let Some(video) = src.local_movie(parent) {
                    v.associate(&video, &src.fingerprint)?;
                }
            }
        }
        let file = v
            .file(&n.meta.id)
            .map_err(|_| "未找到这条笔记，请先打开对应的笔记本")?;
        if fs::canonicalize(&file).map_err(err)? != fs::canonicalize(&path).map_err(err)? {
            return Err("当前笔记本中已有同一编号的另一份笔记，未覆盖".into());
        }
        v.read(&n.meta.id)
    })
    .await
    .map_err(err)?
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Candidate {
    old: Movie,
    new: PathBuf,
    fingerprint: String,
    reason: String,
    duration: u64,
    count: usize,
    exact: bool,
}
fn probe(path: &Path) -> u64 {
    crate::playlist::preview(path, false)
        .ok()
        .and_then(|info| info["duration"].as_f64())
        .map_or(0, |s| (s * 1000.).round() as u64)
}
fn grouped(notes: Vec<Note>) -> BTreeMap<Movie, Vec<Note>> {
    let mut by_path: BTreeMap<Movie, Vec<Note>> = BTreeMap::new();
    for n in notes {
        by_path
            .entry(Movie {
                path: n.meta.media_path.clone(),
                fingerprint: n.meta.media_fingerprint.clone(),
            })
            .or_default()
            .push(n)
    }
    by_path
}

fn inventory(folder: &Path, config: &Config) -> Result<Vec<(PathBuf, u64)>> {
    let types = config.formats()?;
    let mut dirs = vec![folder.to_owned()];
    let mut files = vec![];
    while let Some(dir) = dirs.pop() {
        let contents = match fs::read_dir(&dir) {
            Ok(d) => d,
            Err(e) if dir == folder => return Err(err(e)),
            Err(_) => continue,
        };
        for f in contents.flatten() {
            let Ok(kind) = f.file_type() else { continue };
            let file = f.path();
            if kind.is_dir()
                && !is_bundle(&file)
                && !f.file_name().to_string_lossy().starts_with('.')
            {
                dirs.push(file)
            } else if kind.is_file()
                && file
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| types.iter().any(|t| t.eq_ignore_ascii_case(x)))
            {
                if let Ok(m) = f.metadata() {
                    files.push((file, m.len()))
                }
            }
        }
    }
    files.sort();
    Ok(files)
}
fn candidates(
    notes: Vec<Note>,
    config: Config,
    folder: &Path,
    source: Option<&Path>,
    single: Option<&Movie>,
) -> Result<Vec<Candidate>> {
    let movies = if single.is_some() {
        vec![(folder.to_owned(), folder.metadata().map_err(err)?.len())]
    } else {
        inventory(folder, &config)?
    };
    let mut hashes: HashMap<PathBuf, String> = HashMap::new();
    let mut result = vec![];
    for (old, entries) in grouped(notes) {
        if single.is_some_and(|movie| movie != &old)
            || source.is_some_and(|base| !Path::new(&old.path).starts_with(base))
        {
            continue;
        }
        let m = &entries[0].meta;
        let mut best = vec![];
        let mut rank = 0;
        for (file, size) in &movies {
            let name = basename(&old.path).eq_ignore_ascii_case(&basename(&file.to_string_lossy()));
            if single.is_none() && !name && (m.media_bytes == 0 || m.media_bytes != *size) {
                continue;
            }
            let hash = hashes
                .entry(file.clone())
                .or_insert_with(|| fingerprint(file).unwrap_or_default());
            if hash.is_empty() {
                continue;
            }
            let exact = *hash == m.media_fingerprint;
            if single.is_none() && !exact && (!m.media_fingerprint.is_empty() || !name) {
                continue;
            }
            let relative = source
                .and_then(|base| Path::new(&old.path).strip_prefix(base).ok())
                .is_some_and(|rel| folder.join(rel) == *file);
            let value = if exact { 4 } else { 0 } + if relative { 2 } else { 0 } + u8::from(name);
            if value < rank {
                continue;
            }
            if value > rank {
                rank = value;
                best.clear()
            }
            let duration = probe(file);
            let same_time = duration > 0
                && m.media_duration_ms > 0
                && m.media_duration_ms.abs_diff(duration) <= 1000;
            let reason = if exact {
                "采样指纹和大小一致"
            } else if !m.media_fingerprint.is_empty() {
                "指纹不同，请确认是否为另一版本"
            } else if name && same_time {
                "文件名和时长相符，旧笔记无指纹"
            } else if name {
                "文件名相符，旧笔记无指纹"
            } else {
                "手动指定，请核对影片和时间码"
            };
            best.push(Candidate {
                old: old.clone(),
                new: file.clone(),
                fingerprint: hash.clone(),
                reason: reason.to_string(),
                duration,
                count: entries.len(),
                exact,
            });
        }
        if best.len() > 1 {
            for b in &mut best {
                b.exact = false;
                b.reason = "有多个匹配文件，请选择其中一个".into()
            }
        }
        result.extend(best);
    }
    Ok(result)
}

#[tauri::command]
pub async fn find_movies(
    state: Shared<'_>,
    path: PathBuf,
    source: Option<PathBuf>,
    single: Option<Movie>,
) -> Result<Vec<Candidate>> {
    if !path.is_absolute()
        || (single.is_some() && !path.is_file())
        || (single.is_none() && !ordinary_dir(&path))
    {
        return Err("请选择有效的影片或文件夹".into());
    }
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let (notes, config) = {
            let v = lock(&db)?;
            (v.list(&json!({}))?, v.config.clone())
        };
        candidates(notes, config, &path, source.as_deref(), single.as_ref())
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn relink_movies(
    state: Shared<'_>,
    root: PathBuf,
    choices: Vec<Candidate>,
) -> Result<Value> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut updated = 0;
        let mut issues = vec![];
        let mut moves = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for c in &choices {
            if !seen.insert(&c.old) {
                return Err("同一部影片只能选择一个目标".into());
            }
        }
        for c in choices {
            let run = || -> Result<usize> {
                if !c.new.is_absolute() || fingerprint(&c.new).as_deref() != Some(&c.fingerprint) {
                    return Err("目标文件已变化，请重新检查".into());
                }
                let v = lock(&db)?;
                if v.root != root {
                    return Err("笔记本已切换".into());
                }
                v.relink(&c.old, &c.new, &c.fingerprint, c.duration, Some(c.count))
            };
            match run() {
                Ok(n) => {
                    updated += n;
                    if !Path::new(&c.old.path).is_file()
                        || fingerprint(Path::new(&c.old.path)).as_deref()
                            == Some(&c.old.fingerprint)
                    {
                        moves.insert(c.old.path, c.new);
                    }
                }
                Err(e) => issues.push(format!("{} · {e}", basename(&c.old.path))),
            }
        }
        Ok(json!({"updated":updated,"issues":issues,"moves":moves}))
    })
    .await
    .map_err(err)?
}

impl Vault {
    fn health(&self) -> Result<Value> {
        let notes = self.list(&json!({}))?;
        let total = notes.len();
        let mut videos = vec![];
        let mut missing = 0;
        let mut damaged = vec![];
        let mut dirs = BTreeSet::new();
        for (movie, entries) in grouped(notes) {
            let path = movie.path;
            let hash = fingerprint(Path::new(&path));
            let state = if hash.is_none() {
                "找不到原片"
            } else if entries.iter().any(|n| {
                !n.meta.media_fingerprint.is_empty()
                    && Some(&n.meta.media_fingerprint) != hash.as_ref()
            }) {
                "原片指纹不同"
            } else {
                ""
            };
            if !state.is_empty() {
                missing += 1
            }
            if let Some(parent) = Path::new(&path).parent() {
                dirs.insert(parent.to_owned());
            }
            for n in &entries {
                let m = &n.meta;
                let mut bad = vec![];
                if self.read(&m.id).is_err() {
                    bad.push("Markdown")
                }
                for (name, rel) in [
                    ("剧照", &m.frame_image),
                    ("原声", &m.audio_clip),
                    ("上下文", &m.context_clip),
                ] {
                    if !rel.is_empty()
                        && !self.asset(&m.id, rel).is_ok_and(|file| {
                            file.metadata().is_ok_and(|a| a.is_file() && a.len() > 0)
                        })
                    {
                        bad.push(name)
                    }
                }
                if [&m.subtitle_file, &m.secondary_file]
                    .iter()
                    .any(|s| !s.is_empty() && !Path::new(s).is_file())
                {
                    bad.push("外挂字幕")
                }
                if !bad.is_empty() {
                    damaged.push(json!({"id":m.id,"title":m.media_title,"time":m.timestamp_display,"items":bad}));
                }
            }
            videos.push(json!({"path":path,"fingerprint":movie.fingerprint,"count":entries.len(),"problem":state}));
        }
        let offline = self
            .locations
            .borrow()
            .iter()
            .filter(|p| !is_bundle(p))
            .cloned()
            .collect::<Vec<_>>();
        Ok(
            json!({"notes":total,"videos":videos,"missing":missing,"damaged":damaged,"dirs":dirs,"skipped":self.skipped,"offline":offline}),
        )
    }
}

#[tauri::command]
pub async fn library_health(state: Shared<'_>) -> Result<Value> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || lock(&db)?.health())
        .await
        .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(movie: &Path, id: &str) -> Note {
        let mut n = Note::default();
        n.meta.id = id.into();
        n.meta.media_path = movie.to_string_lossy().into();
        n.meta.media_title = "样片".into();
        n.meta.frame_image = format!("assets/{id}_frame.jpg");
        n.meta.identify();
        n.quote = "Still here.".into();
        n
    }

    #[test]
    fn automatic_relink_only_exact_missing_and_keep_assets() {
        let tmp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(tmp.path().join("notes")).unwrap();
        let movie = tmp.path().join("Movie.mkv");
        fs::write(&movie, b"abcdefg").unwrap();
        let note = v.save(make(&movie, "a")).unwrap();
        let pic = v.asset("a", &note.meta.frame_image).unwrap();
        fs::write(&pic, b"still").unwrap();
        let new = tmp.path().join("重命名.mkv");
        fs::copy(&movie, &new).unwrap();
        let hash = fingerprint(&new).unwrap();
        assert_eq!(v.associate(&new, &hash).unwrap()["fixed"], 0);
        fs::remove_file(&movie).unwrap();
        assert_eq!(v.health().unwrap()["missing"], 1);
        assert_eq!(v.health().unwrap()["damaged"], json!([]));
        assert_eq!(v.associate(&new, &hash).unwrap()["fixed"], 1);
        assert_eq!(v.read("a").unwrap().meta.media_path, new.to_string_lossy());
        assert_eq!(fs::read(&pic).unwrap(), b"still");
        fs::write(&new, b"gfedcba").unwrap();
        assert_eq!(v.health().unwrap()["missing"], 1);
        assert!(v.associate(&new, &fingerprint(&new).unwrap()).unwrap()["conflict"] == true);
        fs::remove_file(pic).unwrap();
        assert_eq!(v.health().unwrap()["damaged"][0]["items"][0], "剧照");
    }
    #[test]
    fn discover_beside_renamed_movie_with_new_vault_and_move_to_custom() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("season");
        fs::create_dir(&folder).unwrap();
        let old = folder.join("One.mkv");
        fs::write(&old, b"sample video").unwrap();
        let mut v = Vault::open(tmp.path().join("first")).unwrap();
        v.config.prefs.insert("noteLocation".into(), json!("video"));
        let n = v.save(make(&old, "a")).unwrap();
        fs::write(v.asset("a", &n.meta.frame_image).unwrap(), b"jpg").unwrap();
        assert!(v.file("a").unwrap().starts_with(sidecar(&old)));
        let renamed = tmp.path().join("new");
        fs::rename(&folder, &renamed).unwrap();
        let movie = renamed.join("renamed.mkv");
        fs::rename(renamed.join("One.mkv"), &movie).unwrap();
        let src = Source::read(&renamed.join("One.mkv.clipplayer")).unwrap();
        assert_eq!(src.local_movie(&renamed), Some(movie.clone()));
        let copy = renamed.join("backup.mkv");
        fs::copy(&movie, &copy).unwrap();
        assert_eq!(src.local_movie(&renamed), None);
        fs::remove_file(copy).unwrap();
        let root = tmp.path().join("notes");
        let mut second = Vault::open(root.clone()).unwrap();
        let info = second
            .associate(&movie, &fingerprint(&movie).unwrap())
            .unwrap();
        assert_eq!(info["fixed"], 1);
        let mut n = second.read("a").unwrap();
        assert_eq!(n.meta.media_path, movie.to_string_lossy());
        // Opening and saving again must not split the sidecar or depend on
        // the first notebook's locations.json after a rename.
        let mut third = Vault::open(tmp.path().join("third")).unwrap();
        third
            .config
            .prefs
            .insert("noteLocation".into(), json!("video"));
        third
            .associate(&movie, &fingerprint(&movie).unwrap())
            .unwrap();
        assert_eq!(
            third.read("a").unwrap().meta.media_path,
            movie.to_string_lossy()
        );
        third.save(make(&movie, "b")).unwrap();
        assert_eq!(
            third.file("b").unwrap().parent(),
            second.file("a").unwrap().parent()
        );
        n.personal = "编辑".into();
        n = second.edit(n).unwrap();
        let recording = second.asset("a", "assets/a_sentence.mp3").unwrap();
        let dir = second
            .relocate("a", &n.rev, "custom", tmp.path().to_str().unwrap())
            .unwrap();
        fs::write(&recording, b"encoded").unwrap();
        second
            .finish_recording("a", "assets/a_sentence.mp3", &recording)
            .unwrap();
        assert_eq!(
            fs::read(dir.join("assets/a_sentence.mp3")).unwrap(),
            b"encoded"
        );
        drop(second);
        let v = Vault::open(root).unwrap();
        assert_eq!(v.list(&json!({})).unwrap().len(), 2);
        assert!(v.file("a").unwrap().starts_with(dir));
        assert_eq!(v.read("a").unwrap().personal, "编辑");
        assert_eq!(
            fs::read(v.asset("a", &n.meta.frame_image).unwrap()).unwrap(),
            b"jpg"
        );
    }
    #[test]
    fn path_reuse_keeps_episodes_separate_in_batch_and_auto_relink() {
        let tmp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(tmp.path().join("notes")).unwrap();
        let movie = tmp.path().join("current.mkv");
        let folder = tmp.path().join("archive");
        fs::create_dir(&folder).unwrap();
        let moved = folder.join("other.mkv");
        fs::write(&movie, b"episode two").unwrap();
        let a = v.save(make(&movie, "first")).unwrap();
        fs::rename(&movie, &moved).unwrap();
        fs::write(&movie, b"episode one").unwrap();
        let b = v.save(make(&movie, "second")).unwrap();
        assert_eq!(v.health().unwrap()["missing"], 1);
        let matches = candidates(
            v.list(&json!({})).unwrap(),
            v.config.clone(),
            &folder,
            None,
            None,
        )
        .unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].count, 1);
        assert_eq!(matches[0].old.fingerprint, a.meta.media_fingerprint);
        assert!(v
            .relink(&matches[0].old, &moved, &matches[0].fingerprint, 0, Some(2))
            .is_err());
        assert_eq!(
            v.read("first").unwrap().meta.media_path,
            movie.to_string_lossy()
        );
        assert_eq!(
            v.associate(&moved, &a.meta.media_fingerprint).unwrap()["fixed"],
            1
        );
        assert_eq!(
            v.read("first").unwrap().meta.media_path,
            moved.to_string_lossy()
        );
        assert_eq!(v.read("second").unwrap().rev, b.rev);
        assert_eq!(v.health().unwrap()["missing"], 0);
    }

    #[test]
    fn relink_rolls_back_notes_index_and_manifest_on_history_error() {
        let tmp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(tmp.path().join("notebook")).unwrap();
        v.config.prefs.insert("noteLocation".into(), json!("video"));
        let movie = tmp.path().join("demo.mkv");
        fs::write(&movie, b"episode").unwrap();
        let a = v.save(make(&movie, "a")).unwrap();
        let b = v.save(make(&movie, "b")).unwrap();
        let manifest = sidecar(&movie).join(MANIFEST);
        let before = fs::read(&manifest).unwrap();
        let moved = tmp.path().join("moved.mkv");
        fs::rename(&movie, &moved).unwrap();
        fs::write(v.root.join("learning.json"), b"incomplete").unwrap();
        assert!(v.associate(&moved, &a.meta.media_fingerprint).is_err());
        assert_eq!(v.read("a").unwrap().rev, a.rev);
        assert_eq!(v.read("b").unwrap().rev, b.rev);
        assert_eq!(v.list(&json!({"path":movie})).unwrap().len(), 2);
        assert_eq!(fs::read(manifest).unwrap(), before);
        assert_eq!(
            fs::read(v.root.join("learning.json")).unwrap(),
            b"incomplete"
        );
    }
    #[test]
    fn batch_does_not_guess_when_fingerprint_differs() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let dest = tmp.path().join("dest");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dest).unwrap();
        let mut notes = vec![];
        for (i, data) in ["aaa", "bbb", "ccc"].iter().enumerate() {
            let file = src.join(format!("{i}.mkv"));
            fs::write(&file, data).unwrap();
            notes.push(make(&file, &i.to_string()));
        }
        fs::write(dest.join("0.mkv"), b"xxx").unwrap();
        fs::write(dest.join("renamed.mkv"), b"bbb").unwrap();
        fs::write(dest.join("2.mkv"), b"ccc").unwrap();
        let choices = candidates(
            notes,
            crate::preferences::DEFAULTS.clone(),
            &dest,
            Some(&src),
            None,
        )
        .unwrap();
        assert_eq!(choices.len(), 2);
        assert!(choices.iter().all(|c| c.exact));
    }
}
