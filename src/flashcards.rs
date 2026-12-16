use crate::{err, lock, vault, Result, Shared};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Seek, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, ZipWriter};

// Split the saved quote at the chosen occurrence, even when a word repeats.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card {
    term: String,
    before: String,
    after: String,
    meaning: String,
    translation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
}

impl Card {
    pub fn insert(mut self, n: &mut vault::Note, replace: bool) -> Result<()> {
        if self.term.trim().is_empty()
            || format!("{}{}{}", self.before, self.term, self.after) != n.quote
        {
            return Err("这条笔记的原句已经修改，请在笔记本中选词制卡".into());
        }
        let key = |term: &str| plain(term).to_lowercase().replace('’', "'");
        if let Some(existing) = n
            .meta
            .flashcards
            .iter_mut()
            .find(|c| key(&c.term) == key(&self.term))
        {
            if replace {
                self.created_at = existing.created_at.clone();
                *existing = self;
            }
        } else {
            self.created_at = Some(Local::now().to_rfc3339());
            n.meta.flashcards.push(self);
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct Entry {
    id: String,
    source: String,
    #[serde(flatten)]
    card: Card,
}

pub fn directory(root: &Path) -> Result<PathBuf> {
    let dir = root.join("flashcards");
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir)
}

fn output(root: &Path, name: &str) -> Result<PathBuf> {
    Ok(directory(root)?.join(format!(
        "{}_{}",
        Local::now().format("%Y%m%d-%H%M%S-%9f"),
        name
    )))
}

#[tauri::command]
pub async fn export_image(
    state: Shared<'_>,
    term: String,
    image: String,
    format: String,
) -> Result<PathBuf> {
    let bytes = STANDARD.decode(image).map_err(err)?;
    match format.as_str() {
        "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => (),
        "jpg" if bytes.starts_with(b"\xff\xd8\xff") => (),
        _ => return Err("闪卡图片格式无效".into()),
    }
    let label: String = term
        .chars()
        .take(42)
        .map(|ch| {
            if ch.is_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let db = state.vault()?;
    let path = output(&lock(&db)?.root, &format!("{label}.{format}"))?;
    vault::write(&path, &bytes)?;
    Ok(path)
}

#[tauri::command]
pub async fn export_deck(
    state: Shared<'_>,
    cards: Vec<Entry>,
    format: String,
    frames: bool,
    audio: Option<String>,
) -> Result<PathBuf> {
    if cards.is_empty() || cards.iter().any(|entry| entry.card.term.trim().is_empty()) {
        return Err("请选择有效的闪卡".into());
    }
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let root = lock(&db)?.root.clone();
        if format == "tsv" {
            let path = output(&root, "Clipplayer.tsv")?;
            vault::write(&path, tsv(&cards).as_bytes())?;
            return Ok(path);
        }
        if format != "apkg" {
            return Err("未知闪卡格式".into());
        }
        let path = output(&root, "Clipplayer.apkg")?;
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
        package(&mut file, &cards, |id| {
            let v = lock(&db)?;
            let n = v.read(id)?;
            let load = |rel: &str| -> Result<Option<Vec<u8>>> {
                if rel.is_empty() {
                    return Ok(None);
                }
                match fs::read(v.asset(id, rel)?) {
                    Ok(bytes) if !bytes.is_empty() => Ok(Some(bytes)),
                    Ok(_) => Ok(None),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(err(e)),
                }
            };
            let m = &n.meta;
            let frame = if frames {
                load(&m.frame_image)?.filter(|b| b.starts_with(b"\xff\xd8\xff"))
            } else {
                None
            };
            let sound = recording(m, audio.as_deref(), load)?;
            Ok((frame, sound))
        })?;
        file.persist_noclobber(&path).map_err(err)?;
        Ok(path)
    })
    .await
    .map_err(err)?
}

fn recording(
    m: &vault::Meta,
    selection: Option<&str>,
    load: impl Fn(&str) -> Result<Option<Vec<u8>>>,
) -> Result<Option<Vec<u8>>> {
    let (first, fallback) = match selection {
        Some("none") => return Ok(None),
        Some("context") => (&m.context_clip, &m.audio_clip),
        _ => (&m.audio_clip, &m.context_clip),
    };
    match load(first)? {
        None => load(fallback),
        data => Ok(data),
    }
}

fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// Two plain fields without a header for generic importers.
fn tsv(entries: &[Entry]) -> String {
    let mut text = String::new();
    for entry in entries {
        let c = &entry.card;
        let example = format!("{}{}{}", c.before, c.term, c.after);
        let back = [&c.meaning, &example, &c.translation, &entry.source]
            .map(|s| plain(s))
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        for (value, separator) in [(plain(&c.term), '\t'), (back, '\n')] {
            if value.contains('"') || value.starts_with('#') {
                text.push('"');
                text.push_str(&value.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(&value);
            }
            text.push(separator);
        }
    }
    text
}

fn html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\u{1f}', " ")
        .replace('\n', "<br>")
}

// Anki's legacy schema 11 deck format. Fixed deck/model IDs and a stable GUID
// per note + term let a later export update a definition without merging shows.
const MODEL: i64 = 1743128101;
const DECK: i64 = 1743128102;

fn collection(
    entries: &[Entry],
    now: i64,
    frames: &HashMap<&str, String>,
) -> rusqlite::Result<Connection> {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch("
        CREATE TABLE col(id integer primary key,crt integer,mod integer,scm integer,ver integer,dty integer,usn integer,ls integer,conf text,models text,decks text,dconf text,tags text);
        CREATE TABLE notes(id integer primary key,guid text,mid integer,mod integer,usn integer,tags text,flds text,sfld integer,csum integer,flags integer,data text);
        CREATE TABLE cards(id integer primary key,nid integer,did integer,ord integer,mod integer,usn integer,type integer,queue integer,due integer,ivl integer,factor integer,reps integer,lapses integer,left integer,odue integer,odid integer,flags integer,data text);
        CREATE TABLE revlog(id integer primary key,cid integer,usn integer,ease integer,ivl integer,lastIvl integer,factor integer,time integer,type integer);
        CREATE TABLE graves(usn integer,oid integer,type integer);
    ")?;
    let fields = ["Term", "Meaning", "Example", "Translation", "Source", "Frame"].into_iter().enumerate()
        .map(|(i, name)| json!({"name":name,"ord":i,"font":"Arial","size":20,"rtl":false,"sticky":false}))
        .collect::<Vec<_>>();
    let model = json!({
        "id":MODEL, "name":"Clipplayer Vocabulary", "type":0, "sortf":0, "did":DECK,
        "mod":0, "usn":-1, "flds":fields, "req":[[0,"any",[0]]],
        "latexPre":"", "latexPost":"", "latexsvg":false,
        "css":".card{font:20px/1.6 'Segoe UI',sans-serif;text-align:center;overflow-wrap:anywhere}.term{font:bold 34px Georgia,serif;margin:1em auto}.example{margin:1em auto .3em;max-width:34em}.example b{border-bottom:3px solid #9981ed}.source{opacity:.7;font-size:14px;margin:2em auto}hr{border:0;border-top:1px solid #9996}",
        "tmpls":[{"name":"Vocabulary","ord":0,"qfmt":"<div class=term>{{Term}}</div>",
          "afmt":"{{FrontSide}}<hr id=answer>{{Meaning}}<div class=example>{{Example}}</div>{{Translation}}<div class=source>{{Source}}</div>{{Frame}}",
          "did":null,"bqfmt":"","bafmt":""}]
    });
    let deck = json!({
        "id":DECK,"name":"Clipplayer","mod":0,"usn":-1,"conf":1,"dyn":0,"desc":"",
        "collapsed":false,"browserCollapsed":false,"extendNew":0,"extendRev":0,
        "lrnToday":[0,0],"revToday":[0,0],"newToday":[0,0],"timeToday":[0,0]
    });
    let tx = db.transaction()?;
    let seconds = now / 1000;
    tx.execute(
        "INSERT INTO col VALUES(1,?1,?2,?2,11,0,0,0,'{}',?3,?4,'{}','{}')",
        params![
            seconds,
            now,
            json!({MODEL.to_string():model}).to_string(),
            json!({DECK.to_string():deck}).to_string()
        ],
    )?;
    for (i, entry) in entries.iter().enumerate() {
        let c = &entry.card;
        let term = plain(&c.term);
        let guid =
            blake3::hash(format!("clipplayer:{}:{}", entry.id, term.to_lowercase()).as_bytes())
                .to_hex();
        let example = format!(
            "{}<b>{}</b>{}",
            html(&c.before),
            html(&c.term),
            html(&c.after)
        );
        let values = [
            html(&term),
            html(&c.meaning),
            example,
            html(&c.translation),
            html(&entry.source),
            frames.get(entry.id.as_str()).cloned().unwrap_or_default(),
        ]
        .join("\x1f");
        // Anki's first field checksum is the high 32 bits of SHA-1.
        let checksum = u32::from_be_bytes(Sha1::digest(term.as_bytes())[..4].try_into().unwrap());
        let id = now - (entries.len() - i) as i64;
        tx.execute(
            "INSERT INTO notes VALUES(?,?,?,?, -1,'',?,?,?,0,'')",
            params![id, &guid[..20], MODEL, seconds, values, term, checksum],
        )?;
        tx.execute(
            "INSERT INTO cards VALUES(?1,?1,?2,0,?3,-1,0,0,?4,0,0,0,0,0,0,0,0,'')",
            params![id, DECK, seconds, i + 1],
        )?;
    }
    tx.commit()?;
    Ok(db)
}

type MediaPair = (Option<Vec<u8>>, Option<Vec<u8>>);
// Preserve the original six fields and stable note model for existing Anki
// users. The last field is the back-side media block, with optional sound.
fn package(
    writer: impl Write + Seek,
    entries: &[Entry],
    mut load: impl FnMut(&str) -> Result<MediaPair>,
) -> Result<()> {
    let mut zip = ZipWriter::new(writer);
    let options = SimpleFileOptions::default();
    let mut frames = HashMap::new();
    let mut media = HashMap::new();
    let mut stored = HashSet::new();
    for entry in entries {
        let id = entry.id.as_str();
        if frames.contains_key(id) {
            continue;
        }
        let mut tag = String::new();
        let (frame, sound) = load(id)?;
        for (ext, content) in [("jpg", frame), ("mp3", sound)] {
            let Some(bytes) = content else { continue };
            let index = media.len().to_string();
            let name = format!("clipplayer_{}.{ext}", &blake3::hash(&bytes).to_hex()[..24]);
            if ext == "mp3" {
                tag += &format!("<div>[sound:{name}]</div>");
            } else {
                tag += &format!(r#"<img src="{name}" style="max-width:100%;width:520px">"#);
            }
            if stored.insert(name.clone()) {
                zip.start_file(&index, options).map_err(err)?;
                zip.write_all(&bytes).map_err(err)?;
                media.insert(index, name);
            }
        }
        frames.insert(id, tag);
    }
    let db = collection(entries, Local::now().timestamp_millis(), &frames).map_err(err)?;
    zip.start_file("collection.anki2", options).map_err(err)?;
    zip.write_all(&db.serialize("main").map_err(err)?)
        .map_err(err)?;
    zip.start_file("media", options).map_err(err)?;
    serde_json::to_writer(&mut zip, &media).map_err(err)?;
    zip.finish().map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn entries() -> Vec<Entry> {
        ["a", "b"]
            .map(|id| Entry {
                id: id.into(),
                source: format!("Show {id} · 00:00:12"),
                card: Card {
                    created_at: None,
                    term: "just in time".into(),
                    meaning: "刚好赶上".into(),
                    before: "We <made> it ".into(),
                    after: ".\n\"Hi\"".into(),
                    translation: "我们\t刚好赶上了。".into(),
                },
            })
            .into()
    }

    #[test]
    fn missing_recording_uses_existing_alternative_unless_silent() {
        let m = vault::Meta {
            audio_clip: "line.mp3".into(),
            context_clip: "context.mp3".into(),
            ..Default::default()
        };
        for (mode, missing) in [("sentence", "line.mp3"), ("context", "context.mp3")] {
            let data = recording(&m, Some(mode), |file| {
                Ok((file != missing).then(|| vec![1, 2, 3]))
            })
            .unwrap();
            assert_eq!(data, Some(vec![1, 2, 3]));
        }
        assert!(recording(&m, Some("none"), |_| panic!(
            "silent export must not read media"
        ))
        .unwrap()
        .is_none());
    }

    #[test]
    fn duplicate_notes_share_identical_anki_media() {
        let mut bytes = Vec::new();
        package(Cursor::new(&mut bytes), &entries(), |_| {
            Ok((Some(vec![255, 216, 255]), Some(vec![73, 68, 51])))
        })
        .unwrap();
        let archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(archive.len(), 4);
    }

    #[test]
    fn one_frame_for_multiple_terms() {
        let mut cards = entries();
        cards[1].id = cards[0].id.clone();
        cards[1].card.term = "time".into();
        let mut bytes = Vec::new();
        package(Cursor::new(&mut bytes), &cards, |_| {
            Ok((Some(vec![255, 216, 255]), Some(vec![73, 68, 51])))
        })
        .unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(archive.len(), 4);
        let media: HashMap<String, String> =
            serde_json::from_reader(archive.by_name("media").unwrap()).unwrap();
        assert_eq!(media.len(), 2);
        assert!(media["0"].ends_with(".jpg"));
        assert!(media["1"].ends_with(".mp3"));
        let mut database = vec![];
        std::io::Read::read_to_end(
            &mut archive.by_name("collection.anki2").unwrap(),
            &mut database,
        )
        .unwrap();
        let tag = format!("[sound:{}]", media["1"]);
        assert_eq!(
            database
                .windows(tag.len())
                .filter(|s| *s == tag.as_bytes())
                .count(),
            2
        );
    }

    #[test]
    fn portable_tsv() {
        let text = tsv(&entries());
        assert_eq!(text.lines().count(), 2);
        assert_eq!(text.matches('\t').count(), 2);
        assert!(text.contains("just in time. \"\"Hi\"\""));
    }

    #[test]
    fn separate_contexts_and_stable_updates() {
        let mut cards = entries();
        let read = |db: &Connection| {
            db.prepare("SELECT guid,flds FROM notes ORDER BY id")
                .unwrap()
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        let rows = read(&collection(&cards, 12345000, &HashMap::new()).unwrap());
        assert_ne!(rows[0].0, rows[1].0);
        assert!(rows[0]
            .1
            .contains("&lt;made&gt; it <b>just in time</b>.<br>"));
        cards[0].card.meaning = "及时".into();
        let updated = read(&collection(&cards, 98765000, &HashMap::new()).unwrap());
        assert_eq!(rows[0].0, updated[0].0);
        assert_ne!(rows[0].1, updated[0].1);
        let mut bytes = Vec::new();
        package(Cursor::new(&mut bytes), &cards, |_| Ok((None, None))).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(archive.len(), 2);
        assert!(archive.by_name("collection.anki2").unwrap().size() > 0);
    }
}
