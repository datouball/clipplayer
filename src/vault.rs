pub mod library;
pub mod templates;
use crate::{err, player::Player, Result};
use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub pause_on_mark: bool,
    pub capture_audio: bool,
    pub auto_asr: bool,
    pub auto_ai: bool,
    pub asr_mode: String,
    pub whisper_cli: String,
    pub whisper_model: String,
    pub asr_prompt: String,
    pub asr_url: String,
    pub asr_model: String,
    pub ai_url: String,
    pub ai_model: String,
    pub ocr_language: String,
    pub template: String,
    pub aspect_ratio: String,
    pub prefs: BTreeMap<String, Value>,
    pub mpv: BTreeMap<String, Value>,
    pub keys: BTreeMap<String, String>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            pause_on_mark: false,
            capture_audio: true,
            auto_asr: false,
            auto_ai: false,
            asr_mode: "local".into(),
            whisper_cli: "whisper-cli".into(),
            whisper_model: String::new(),
            asr_prompt: String::new(),
            asr_url: String::new(),
            asr_model: "whisper-1".into(),
            ai_url: "http://localhost:11434/v1".into(),
            ai_model: String::new(),
            ocr_language: "eng".into(),
            template: "paper".into(),
            aspect_ratio: "4:5".into(),
            prefs: BTreeMap::new(),
            mpv: BTreeMap::new(),
            keys: BTreeMap::new(),
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Meta {
    pub id: String,
    pub created_at: String,
    pub media_title: String,
    pub media_path: String,
    pub timestamp_ms: u64,
    pub timestamp_display: String,
    pub source_method: String,
    pub verified: bool,
    pub favorite: bool,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shared_comment: String,
    pub frame_image: String,
    pub audio_clip: String,
    pub frame_ms: Option<u64>,
    pub fps: f64,
    pub audio_track: String,
    pub subtitle_track: String,
    pub audio_index: usize,
    pub subtitle_file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_ms: Option<u64>,
    pub card_options: Value,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flashcards: Vec<crate::flashcards::Card>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Note {
    #[serde(flatten)]
    pub meta: Meta,
    pub quote: String,
    pub translation: String,
    pub vocab: String,
    pub personal: String,
    pub rev: String,
}
pub fn time(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn revision(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}
fn safe_name(s: &str) -> String {
    let clean: String = s
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = clean.trim_matches([' ', '.']);
    if name.is_empty() {
        "Untitled".into()
    } else {
        name.to_string()
    }
}
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&tmp, bytes).map_err(err)?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(tmp);
        err(e)
    })
}
#[derive(Deserialize)]
pub struct CueSelection {
    path: String,
    sid: String,
    start: u64,
    text: String,
}

impl Note {
    pub fn capture(p: &Player, c: &Config, cue: Option<CueSelection>) -> Result<Self> {
        if !p.loaded {
            return Err("请先打开视频".into());
        }
        let sid = p.prop("sid");
        let delay = (p.num("sub-delay") * 1000.).round() as i64;
        let (ms, quote, subtitle_ms) = if let Some(cue) = cue {
            if p.path != cue.path || sid != cue.sid || cue.text.trim().is_empty() {
                return Err("视频或字幕轨已变更，请重新选择字幕".into());
            }
            let ms = cue.start.saturating_add_signed(delay);
            if p.num("duration") > 0. && ms as f64 >= p.num("duration") * 1000. {
                return Err("字幕时间超出视频时长，请调整字幕时间".into());
            }
            (ms, cue.text, Some(cue.start))
        } else {
            let ms = (p.num("time-pos") * 1000.).round() as u64;
            (
                ms,
                p.prop("sub-text").trim().to_string(),
                (delay != 0).then(|| ms.saturating_add_signed(-delay)),
            )
        };
        if c.pause_on_mark {
            p.put("pause", "yes")?
        }
        let now = Local::now();
        let id = now.format("%Y%m%d-%H%M%S-%9f").to_string();
        let title = Path::new(&p.path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let aid = p.prop("aid");
        let audio_index = p
            .tracks
            .iter()
            .filter(|t| t["kind"] == "audio")
            .position(|t| t["id"] == aid)
            .unwrap_or(0);
        let subtitle_file = p
            .tracks
            .iter()
            .find(|t| t["kind"] == "sub" && t["id"] == sid)
            .and_then(|t| t["external"].as_str())
            .unwrap_or_default()
            .to_owned();
        let meta = Meta {
            created_at: now.to_rfc3339(),
            media_title: title,
            media_path: p.path.clone(),
            timestamp_ms: ms,
            timestamp_display: time(ms),
            source_method: if quote.is_empty() {
                "manual"
            } else {
                "soft_sub"
            }
            .into(),
            frame_image: format!("assets/{id}_frame.jpg"),
            frame_ms: Some(ms),
            fps: p.num("container-fps"),
            audio_track: aid,
            subtitle_track: sid,
            audio_index,
            subtitle_file,
            subtitle_ms,
            card_options: json!({"show_frame":true,"show_sentence_trans":true,"show_vocab_notes":true,"show_source":true,"aspect_ratio":c.aspect_ratio,"template":c.template}),
            id,
            ..Default::default()
        };
        Ok(Self {
            meta,
            quote,
            ..Default::default()
        })
    }
    fn encode(&self) -> Result<String> {
        let quote = self
            .quote
            .trim()
            .lines()
            .map(|s| format!("> {s}"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(format!("---\n{}---\n\n## Quote\n{}\n\n## Translation\n{}\n\n## Vocab & Notes\n{}\n\n## Personal Note\n{}\n",serde_yaml::to_string(&self.meta).map_err(err)?,quote,self.translation.trim(),self.vocab.trim(),self.personal.trim()))
    }
    fn decode(raw: &str) -> Result<Self> {
        let s = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (yaml, body) = s
            .strip_prefix("---\n")
            .and_then(|s| s.split_once("\n---\n"))
            .ok_or("缺少 YAML 元数据")?;
        let meta: Meta = serde_yaml::from_str(yaml).map_err(err)?;
        if meta.id.is_empty()
            || !meta
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("无效笔记 ID".into());
        }
        let (q, body) = body
            .trim_start()
            .strip_prefix("## Quote\n")
            .and_then(|b| b.split_once("\n## Translation\n"))
            .ok_or("缺少原句或翻译标题")?;
        let (t, body) = body
            .split_once("\n## Vocab & Notes\n")
            .ok_or("缺少词语标题")?;
        let (v, n) = body
            .split_once("\n## Personal Note\n")
            .ok_or("缺少笔记标题")?;
        let quote = q
            .trim()
            .lines()
            .map(|l| l.strip_prefix("> ").unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(Self {
            meta,
            quote,
            translation: t.trim().into(),
            vocab: v.trim().into(),
            personal: n.trim().into(),
            rev: revision(raw),
        })
    }
}

pub struct Vault {
    pub root: PathBuf,
    pub config: Config,
    db: Connection,
    pub skipped: Vec<String>,
}
impl Vault {
    pub fn open(root: PathBuf) -> Result<Self> {
        for dir in ["shows", ".index", "templates"] {
            fs::create_dir_all(root.join(dir)).map_err(err)?
        }
        let file = root.join("config.toml");
        if !file.exists() {
            write(&file, include_bytes!("../config.toml"))?
        }
        let mut config: Config =
            toml::from_str(&fs::read_to_string(file).map_err(err)?).map_err(err)?;
        config.complete();
        let db = Connection::open(root.join(".index/cache.db")).map_err(err)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS clips(id TEXT PRIMARY KEY, path TEXT UNIQUE, data TEXT, created TEXT, media TEXT, favorite INTEGER, verified INTEGER, search TEXT);").map_err(err)?;
        let mut v = Self {
            root,
            config,
            db,
            skipped: vec![],
        };
        v.rebuild()?;
        Ok(v)
    }
    pub fn rebuild(&mut self) -> Result<usize> {
        let mut skipped = vec![];
        let tx = self.db.transaction().map_err(err)?;
        tx.execute("DELETE FROM clips", []).map_err(err)?;
        for d in fs::read_dir(self.root.join("shows")).map_err(err)? {
            let d = d.map_err(err)?;
            if !d.file_type().map_err(err)?.is_dir() {
                continue;
            }
            for f in fs::read_dir(d.path()).map_err(err)? {
                let f = f.map_err(err)?;
                let file = f.path();
                if !f.file_type().map_err(err)?.is_file()
                    || file.extension().is_none_or(|x| x != "md")
                {
                    continue;
                }
                match fs::read_to_string(&file)
                    .map_err(err)
                    .and_then(|s| Note::decode(&s))
                {
                    Ok(n) => {
                        if Self::index(&tx, &file, &n, false).is_err() {
                            skipped.push(file.display().to_string())
                        }
                    }
                    Err(_) => skipped.push(file.display().to_string()),
                }
            }
        }
        tx.commit().map_err(err)?;
        self.skipped = skipped;
        Ok(self.skipped.len())
    }
    fn index(db: &Connection, file: &Path, n: &Note, update: bool) -> Result<()> {
        let op = if update {
            "INSERT OR REPLACE"
        } else {
            "INSERT"
        };
        let m = &n.meta;
        let search = format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}",
            m.media_title,
            m.tags.join(" "),
            n.quote,
            n.translation,
            n.vocab,
            n.personal,
            m.shared_comment
        )
        .to_lowercase();
        db.execute(
            &format!("{op} INTO clips VALUES(?,?,?,?,?,?,?,?)"),
            params![
                m.id,
                file.to_string_lossy(),
                serde_json::to_string(n).map_err(err)?,
                m.created_at,
                m.media_path,
                m.favorite,
                m.verified,
                search
            ],
        )
        .map_err(err)?;
        Ok(())
    }
    pub fn list(&self, q: &Value) -> Result<Vec<Note>> {
        let field = |key: &str| q[key].as_str().unwrap_or_default();
        let mut st=self.db.prepare("SELECT data FROM clips WHERE (?1='' OR media=?1) AND instr(search,?2)>0 AND (?3!='favorite' OR favorite=1) AND (?3!='todo' OR verified=0) AND (?3!='done' OR verified=1) AND (?4='' OR EXISTS (SELECT 1 FROM json_each(data,'$.tags') WHERE value=?4)) ORDER BY created DESC").map_err(err)?;
        let rows = st
            .query_map(
                params![
                    field("path"),
                    field("text").to_lowercase(),
                    field("filter"),
                    field("tag")
                ],
                |row| row.get::<_, String>(0),
            )
            .map_err(err)?;
        rows.map(|r| serde_json::from_str(&r.map_err(err)?).map_err(err))
            .collect()
    }
    pub fn file(&self, id: &str) -> Result<PathBuf> {
        let s: String = self
            .db
            .query_row("SELECT path FROM clips WHERE id=?", [id], |r| r.get(0))
            .map_err(err)?;
        let p = PathBuf::from(s);
        if !p.starts_with(self.root.join("shows"))
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("笔记路径无效".into());
        }
        Ok(p)
    }
    pub fn read(&self, id: &str) -> Result<Note> {
        let note = Note::decode(&fs::read_to_string(self.file(id)?).map_err(err)?)?;
        if note.meta.id != id {
            return Err("笔记已移动，请重建索引".into());
        }
        Ok(note)
    }
    pub fn asset(&self, id: &str, relative: &str) -> Result<PathBuf> {
        let file = self.file(id)?;
        let name = relative.strip_prefix("assets/").ok_or("未找到素材")?;
        if name.is_empty() || name.contains(['/', '\\', ':']) || name == ".." || name == "." {
            return Err("无效素材路径".into());
        }
        Ok(file.parent().unwrap().join("assets").join(name))
    }
    pub fn save(&self, mut n: Note) -> Result<Note> {
        let file = if n.rev.is_empty() {
            self.resolve_template(&mut n.meta.card_options);
            let dir = self.root.join("shows").join(safe_name(&n.meta.media_title));
            fs::create_dir_all(dir.join("assets")).map_err(err)?;
            let path = dir.join(format!(
                "{}_{}.md",
                n.meta.timestamp_display.replace(':', ""),
                n.meta.id
            ));
            if path.exists() {
                return Err("已存在同名笔记".into());
            }
            path
        } else {
            let path = self.file(&n.meta.id)?;
            if self.read(&n.meta.id)?.rev != n.rev {
                return Err("此笔记已被修改，请重新打开后再保存".into());
            }
            path
        };
        let raw = n.encode()?;
        write(&file, raw.as_bytes())?;
        n.rev = revision(&raw);
        Self::index(&self.db, &file, &n, true)?;
        Ok(n)
    }
    pub fn edit(&self, changes: Note) -> Result<Note> {
        let mut n = self.read(&changes.meta.id)?;
        if n.rev != changes.rev {
            return Err("内容已更新，请重新打开笔记后再保存".into());
        }
        if matches!(
            changes.meta.source_method.as_str(),
            "ocr" | "asr" | "manual" | "soft_sub"
        ) {
            n.meta.source_method = changes.meta.source_method;
        }
        n.quote = changes.quote;
        n.translation = changes.translation;
        n.vocab = changes.vocab;
        n.personal = changes.personal;
        n.meta.tags = changes.meta.tags;
        n.meta.shared_comment = changes.meta.shared_comment;
        n.meta.favorite = changes.meta.favorite;
        n.meta.verified = changes.meta.verified;
        n.meta.card_options = changes.meta.card_options;
        n.meta.flashcards = changes.meta.flashcards;
        self.save(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs TEST_LIBMPV"]
    fn cue_note_uses_selected_text_and_shifted_time_without_seeking() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/sample/Dusk.mkv");
        let mut player = Player::create(0).unwrap();
        player.load(path, 2.5, true).unwrap();
        for _ in 0..150 {
            player.status();
            if player.loaded && player.num("time-pos") > 2.4 && player.prop("seeking") != "yes" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(player.loaded);
        let original = player.num("time-pos");
        let selection = || CueSelection {
            path: path.into(),
            sid: "1".into(),
            start: 10223,
            text: "It's been a long day.".into(),
        };
        let config = Config::default();
        player.action("delay", "0.5").unwrap();
        let note = Note::capture(&player, &config, Some(selection())).unwrap();
        assert_eq!(note.quote, selection().text);
        assert_eq!(note.meta.timestamp_ms, 10723);
        assert_eq!(note.meta.frame_ms, Some(10723));
        assert_eq!(note.meta.subtitle_ms, Some(10223));
        assert_eq!(player.num("time-pos"), original);
        let mut stale = selection();
        stale.sid = "2".into();
        assert!(Note::capture(&player, &config, Some(stale)).is_err());
        player.action("delay", "-0.5").unwrap();
        let earlier = Note::capture(&player, &config, Some(selection())).unwrap();
        assert_eq!(earlier.meta.timestamp_ms, 9723);
        player.load(path, 1., true).unwrap();
        assert_eq!(player.num("sub-delay"), 0.);
    }

    #[test]
    fn round_trip() {
        let mut n = Note::default();
        n.meta.id = "abc-1".into();
        n.meta.tags = vec!["俚语".into()];
        n.quote = "It's fine.\n不用担心".into();
        n.personal = "## 新想法\n测试".into();
        let s = n.encode().unwrap().replace("\n", "\r\n");
        let b = Note::decode(&s).unwrap();
        assert_eq!(b.quote, n.quote);
        assert_eq!(b.personal, n.personal);
        assert_eq!(b.meta.tags, n.meta.tags);
    }
    #[test]
    fn rebuild_search_and_conflict() {
        let root = std::env::temp_dir().join(format!(
            "clipplayer-{}",
            Local::now().timestamp_nanos_opt().unwrap()
        ));
        let mut v = Vault::open(root.clone()).unwrap();
        let n = v
            .save(Note {
                meta: Meta {
                    id: "t-1".into(),
                    media_title: "A:B".into(),
                    tags: vec!["口语".into()],
                    favorite: true,
                    ..Default::default()
                },
                quote: "GOOD".into(),
                ..Default::default()
            })
            .unwrap();
        assert!(v.asset("t-1", "assets/../x").is_err());
        assert_eq!(v.rebuild().unwrap(), 0);
        assert_eq!(
            v.list(&json!({"text":"good","filter":"favorite","tag":"口语"}))
                .unwrap()
                .len(),
            1
        );
        assert!(v.list(&json!({"filter":"done"})).unwrap().is_empty());
        let file = v.file("t-1").unwrap();
        fs::write(&file, n.encode().unwrap().replace("GOOD", "Great")).unwrap();
        assert!(v.edit(n).is_err());
        v.rebuild().unwrap();
        assert_eq!(v.list(&json!({})).unwrap()[0].quote, "Great");
        drop(v);
        fs::remove_dir_all(root).unwrap();
    }
}
