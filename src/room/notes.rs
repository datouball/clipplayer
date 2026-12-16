use super::{Live, Message};
use crate::{
    err, lock,
    player::Player,
    vault::{Note, Vault},
    Result,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

// No paths, files, personal text, API configuration, or arbitrary YAML can
// cross this boundary. Only a session-local key identifies a shared note.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(super) struct Content {
    quote: String,
    translation: String,
    vocab: String,
    comment: String,
    tags: Vec<String>,
    verified: bool,
    source: String,
}
impl From<&Note> for Content {
    fn from(n: &Note) -> Self {
        Self {
            quote: n.quote.trim().to_owned(),
            translation: n.translation.trim().to_owned(),
            vocab: n.vocab.trim().to_owned(),
            comment: n.meta.shared_comment.clone(),
            tags: n.meta.tags.clone(),
            verified: n.meta.verified,
            source: n.meta.source_method.clone(),
        }
    }
}
impl Content {
    fn apply(self, n: &mut Note) -> Result<()> {
        if self.tags.len() > 128
            || !matches!(self.source.as_str(), "soft_sub" | "asr" | "ocr" | "manual")
        {
            return Err("笔记字段不符合要求".into());
        }
        n.quote = self.quote;
        n.translation = self.translation;
        n.vocab = self.vocab;
        n.meta.shared_comment = self.comment;
        n.meta.tags = self.tags;
        n.meta.verified = self.verified;
        n.meta.source_method = self.source;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub(super) struct Change {
    key: [u8; 16],
    sequence: u64,
    ms: u64,
    content: Content,
}
pub(super) struct Link {
    local: String,
    sequence: u64,
    content: Content,
}
impl Live {
    pub fn shared(&self, id: &str) -> bool {
        self.links.values().any(|l| l.local == id)
    }
    pub fn publish(&mut self, n: &Note, create: bool) -> Result<()> {
        if !self.connected || self.path != n.meta.media_path {
            return Ok(());
        }
        let data = Content::from(n);
        let (key, sequence) = match self.links.iter().find(|(_, l)| l.local == n.meta.id) {
            Some((key, link)) => {
                if link.content == data {
                    return Ok(());
                }
                (*key, link.sequence + 1)
            }
            None if create => {
                let mut key = [0; 16];
                getrandom::fill(&mut key).map_err(err)?;
                (key, 1)
            }
            None => return Ok(()),
        };
        let change = Change {
            key,
            sequence,
            ms: n.meta.timestamp_ms,
            content: data.clone(),
        };
        self.send(Message::Edit(change))?;
        self.links.insert(
            key,
            Link {
                local: n.meta.id.clone(),
                sequence,
                content: data,
            },
        );
        Ok(())
    }

    pub(super) fn receive(
        &mut self,
        change: Change,
        v: &Vault,
        p: &Mutex<Player>,
    ) -> Result<(Note, bool, bool)> {
        let (mut n, new, conflict) = if let Some(link) = self.links.get(&change.key) {
            let n = v.read(&link.local)?;
            if n.meta.media_path != self.path || n.meta.timestamp_ms != change.ms {
                return Err("本地笔记的影片或时间已变化，请重新分享".into());
            }
            if change.sequence < link.sequence || change.sequence > link.sequence + 1 {
                return Err("共享笔记的版本不一致，请重新连接".into());
            }
            if Content::from(&n) != link.content {
                return Err("检测到外部修改，已保留本地笔记，请重新分享".into());
            }
            let conflict = change.sequence == link.sequence && link.content != change.content;
            // Concurrent commits use the host's version. Keep the other
            // version as a separate local draft on each machine.
            if conflict {
                let mut draft = n.clone();
                if self.host {
                    change.content.clone().apply(&mut draft)?;
                }
                draft.meta.id = format!(
                    "{}-conflict-{}",
                    n.meta.id,
                    chrono::Local::now()
                        .timestamp_nanos_opt()
                        .unwrap_or_default()
                );
                draft.meta.tags.push("共看冲突副本".into());
                draft.rev.clear();
                v.save(draft)?;
                if self.host {
                    return Ok((n, false, true));
                }
            }
            if link.content == change.content && change.sequence == link.sequence {
                return Ok((n, false, false));
            }
            (n, false, conflict)
        } else {
            if change.sequence != 1 || self.links.len() >= 2048 {
                return Err("共享笔记数量或版本无效".into());
            }
            let player = lock(p)?;
            if player.path != self.path || change.ms > (player.num("duration") * 1000.) as u64 + 500
            {
                return Err("笔记时间超过影片长度".into());
            }
            let mut config = v.config.clone();
            config.pause_on_mark = false;
            let mut n = Note::capture(&player, &config, None)?;
            n.meta.timestamp_ms = change.ms;
            n.meta.subtitle_ms = Some(
                change
                    .ms
                    .saturating_add_signed((-player.num("sub-delay") * 1000.).round() as i64),
            );
            n.meta.timestamp_display = crate::vault::time(change.ms);
            // The local viewer may be at a different line than the sender.
            n.meta.sentence_start_ms = None;
            n.meta.sentence_end_ms = None;
            n.meta.subtitle_raw.clear();
            if let Some(line) =
                crate::subtitles::matching(&player.study.lines, n.meta.subtitle_ms.unwrap())
            {
                n.apply_line(line, false)?;
                n.meta.timestamp_ms = change.ms;
                n.meta.timestamp_display = crate::vault::time(change.ms);
            }
            n.meta.frame_ms = Some(change.ms);
            drop(player);
            n.meta.identify();
            (n, true, false)
        };
        change.content.clone().apply(&mut n)?;
        let saved = v.save(n)?;
        self.links.insert(
            change.key,
            Link {
                local: saved.meta.id.clone(),
                sequence: change.sequence,
                content: change.content,
            },
        );
        Ok((saved, new, conflict))
    }
}
