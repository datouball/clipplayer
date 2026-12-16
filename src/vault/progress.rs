//! Keep learning history separate from the rebuildable Markdown index.
use super::*;
use crate::{lock, Shared};

#[derive(Debug, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct Progress {
    watched: u64,
    played: BTreeMap<u64, u32>,
    words: BTreeMap<String, Vec<u64>>,
    updated: i64,
}
type History = BTreeMap<String, Progress>;

impl Progress {
    fn add(&mut self, delta: Progress) {
        self.watched = self.watched.saturating_add(delta.watched);
        self.updated = Local::now().timestamp_millis();
        for (instant, count) in delta.played {
            let plays = self.played.entry(instant).or_default();
            *plays = plays.saturating_add(count);
        }
        for (term, times) in delta.words {
            let seen = self.words.entry(term).or_default();
            seen.extend(times);
            seen.sort_unstable();
            seen.dedup();
        }
    }
}
impl Vault {
    fn history(&self) -> Result<History> {
        let file = self.root.join("learning.json");
        match fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|_| "学习记录无法读取，已保留原文件 learning.json".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(History::default()),
            Err(e) => Err(err(e)),
        }
    }
    fn store_history(&self, h: &History) -> Result<()> {
        write(
            &self.root.join("learning.json"),
            &serde_json::to_vec(h).map_err(err)?,
        )
    }
    pub(super) fn move_progress(&self, old: &str, new: &str) -> Result<()> {
        let mut h = self.history()?;
        if let Some(data) = h.remove(old) {
            let to = h.entry(new.to_string()).or_default();
            let updated = to.updated.max(data.updated);
            to.add(data);
            to.updated = updated;
            self.store_history(&h)?
        }
        Ok(())
    }
}

#[tauri::command]
pub async fn log_progress(state: Shared<'_>, root: PathBuf, updates: History) -> Result<()> {
    let db = state.vault()?;
    tauri::async_runtime::spawn_blocking(move || {
        let v = lock(&db)?;
        if v.root != root {
            return Err("笔记本已切换，不能合并学习记录".into());
        }
        let mut h = v.history()?;
        for (path, data) in updates {
            h.entry(path).or_default().add(data)
        }
        v.store_history(&h)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn episode_history(state: Shared<'_>) -> Result<History> {
    let db = state.vault()?;
    let v = lock(&db)?;
    v.history()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_survives_reindex_and_move() {
        let tmp = tempfile::tempdir().unwrap();
        let mut v = Vault::open(tmp.path().into()).unwrap();
        let mut h = v.history().unwrap();
        let a = h.entry("A".into()).or_default();
        for time in [10, 10, 20] {
            a.add(Progress {
                watched: 800,
                played: [(time, 1)].into(),
                words: [("today".to_string(), vec![time])].into(),
                ..Default::default()
            });
        }
        v.store_history(&h).unwrap();
        v.rebuild().unwrap();
        v.move_progress("A", "B").unwrap();
        let h = v.history().unwrap();
        assert_eq!(h["B"].watched, 2400);
        assert_eq!(h["B"].played[&10], 2);
        assert_eq!(h["B"].words["today"], [10, 20]);
        assert!(!h.contains_key("A"));
    }
}
