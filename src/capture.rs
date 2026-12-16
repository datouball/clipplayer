use crate::{err, flashcards, lock, media, room, vault, Config, Db, Note, Result, Shared};
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

pub fn prepare(app: AppHandle, db: Db, n: Note, c: Config) {
    let id = n.meta.id.clone();
    let notify = |msg: String| {
        let _ = app.emit("notice", msg);
    };
    let update = |note: &Note| {
        let _ = app.emit("changed", note);
    };
    let run = || -> Result<()> {
        let stem = n.meta.frame_image.trim_end_matches("_frame.jpg");
        let rel = format!("{stem}_clip.mp3");
        let sentence = format!("{stem}_sentence.mp3");
        let (frame, audio, single) = {
            let v = lock(&db)?;
            (
                v.asset(&id, &n.meta.frame_image)?,
                v.asset(&id, &rel)?,
                v.asset(&id, &sentence)?,
            )
        };
        if let Err(e) = media::frame(&n, n.meta.timestamp_ms, &frame) {
            notify(format!("截图失败：{e}"))
        }
        let mut context_ready = false;
        let mut range = None;
        if c.capture_audio && !matches!(n.meta.audio_track.as_str(), "no" | "" | "auto") {
            if let Some((start, end)) = media::sentence_range(&n) {
                match media::cut(&n, &single, start, end) {
                    Ok(()) => range = Some((start, end)),
                    Err(e) => notify(format!("单句音频切片失败：{e}")),
                }
            }
            match media::audio(&n, &audio) {
                Ok(()) => context_ready = true,
                Err(e) => notify(format!("上下文音频切片失败：{e}")),
            }
        }
        let mut fresh = {
            let v = lock(&db)?;
            let mut current = v.read(&id)?;
            // Corrections have their own asset names. Never attach the old
            // job's sound or ASR result to a different sentence.
            if current.meta.frame_image != n.meta.frame_image {
                return Ok(());
            }
            if context_ready || range.is_some() {
                if let Some((start, end)) = range.filter(|_| current.meta.audio_clip.is_empty()) {
                    v.finish_recording(&id, &sentence, &single)?;
                    current.meta.audio_start_ms = Some(start);
                    current.meta.audio_end_ms = Some(end);
                    current.meta.audio_clip = sentence;
                }
                if context_ready {
                    v.finish_recording(&id, &rel, &audio)?;
                    if current.meta.audio_clip.is_empty() {
                        current.meta.audio_clip = rel
                    } else {
                        current.meta.context_clip = rel
                    }
                }
                v.save(current)?
            } else {
                current
            }
        };
        update(&fresh);
        if c.auto_asr && fresh.quote.is_empty() {
            let quote = media::asr(&c, &fresh)?;
            let v = lock(&db)?;
            let mut current = v.read(&id)?;
            if current.meta.frame_image == n.meta.frame_image
                && current.quote.is_empty()
                && !current.meta.verified
            {
                current.quote = quote;
                current.meta.source_method = "asr".into();
                fresh = v.save(current)?;
                drop(v);
                room::publish(&app, &fresh, false);
                update(&fresh)
            } else {
                return Ok(());
            }
        }
        if c.auto_ai
            && !fresh.quote.is_empty()
            && fresh.translation.is_empty()
            && fresh.vocab.is_empty()
        {
            let (t, vocab) = media::analyze(&c, &fresh.quote)?;
            let v = lock(&db)?;
            let mut current = v.read(&id)?;
            if current.meta.frame_image == n.meta.frame_image
                && current.quote == fresh.quote
                && current.translation.is_empty()
                && current.vocab.is_empty()
            {
                current.translation = t;
                current.vocab = vocab;
                let saved = v.save(current)?;
                drop(v);
                room::publish(&app, &saved, false);
                update(&saved)
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        // The note may have been recycled during background capture.
        if lock(&db).is_ok_and(|v| v.file(&id).is_ok()) {
            notify(e)
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct MarkOptions {
    force: bool,
    local_only: bool,
    correct: Option<[String; 2]>,
    card: Option<flashcards::Card>,
    replace_card: bool,
    instant: Option<u64>,
}

fn same_cue(existing: &Note, new: &Note) -> bool {
    let a = &existing.meta;
    let b = &new.meta;
    if a.media_path != b.media_path
        || (!a.media_fingerprint.is_empty()
            && !b.media_fingerprint.is_empty()
            && a.media_fingerprint != b.media_fingerprint)
    {
        return false;
    }
    match (a.sentence_start_ms, b.sentence_start_ms) {
        (Some(_), Some(_)) => {
            a.subtitle_ms == b.subtitle_ms
                && (a.subtitle_raw == b.subtitle_raw || existing.quote == new.quote)
        }
        _ => existing.quote == new.quote && a.timestamp_ms.abs_diff(b.timestamp_ms) < 1500,
    }
}

fn persist(v: &vault::Vault, mut draft: Note, opts: MarkOptions) -> Result<(Note, bool)> {
    if !opts.force {
        let other = v
            .list(&json!({"path":draft.meta.media_path}))?
            .into_iter()
            .find(|n| {
                same_cue(n, &draft)
                    && !opts
                        .correct
                        .as_ref()
                        .is_some_and(|[id, _]| id == &n.meta.id)
            });
        if let Some(other) = other {
            if opts.correct.is_some() {
                return Err("相邻句已经收藏，可撤销这次收藏后打开原笔记".into());
            }
            let mut existing = v.read(&other.meta.id)?;
            if let Some(card) = opts.card {
                card.insert(&mut existing, opts.replace_card)?;
                existing = v.save(existing)?;
            }
            return Ok((existing, true));
        }
    }
    if let Some([id, rev]) = opts.correct {
        let old = v.read(&id)?;
        if old.rev != rev || old.meta.media_path != draft.meta.media_path {
            return Err("笔记已更新，请重新选择".into());
        }
        if old.meta.verified
            || !old.meta.flashcards.is_empty()
            || !old.personal.is_empty()
            || !old.vocab.is_empty()
        {
            return Err("笔记已有编辑内容，请在笔记本中校对，或另存相邻句".into());
        }
        draft.rev = old.rev;
        draft.meta.frame_image = format!("assets/{id}-{}_frame.jpg", draft.meta.id);
        draft.meta.id = id;
        draft.meta.created_at = old.meta.created_at;
        draft.meta.tags = old.meta.tags;
        draft.meta.favorite = old.meta.favorite;
        draft.meta.shared_comment = old.meta.shared_comment;
        draft.meta.card_options = old.meta.card_options;
        draft.meta.extra = old.meta.extra;
    }
    if let Some(card) = opts.card {
        card.insert(&mut draft, false)?
    }
    Ok((v.save(draft)?, false))
}

#[tauri::command]
pub async fn mark(
    app: AppHandle,
    state: Shared<'_>,
    cue: Option<vault::CueSelection>,
    options: Option<MarkOptions>,
) -> Result<Value> {
    let opts = options.unwrap_or_default();
    let db = state.vault()?;
    let mut config = lock(&db)?.config.clone();
    if opts.local_only {
        // The explicit local action runs recognize_local after capture. Do
        // not also start a configured cloud transcription in the background.
        config.auto_asr = false;
        config.auto_ai = false;
    }
    let explicit = cue.is_some();
    let correcting = opts.correct.is_some();
    if let Some([id, _]) = &opts.correct {
        if !explicit {
            return Err("请选择相邻字幕".into());
        }
        if lock(&state.room)?
            .as_ref()
            .is_some_and(|live| live.shared(id))
        {
            return Err("这条笔记正在共看中同步，请退出共看后校对".into());
        }
    }
    let (mut draft, needs_cues) = {
        let player = lock(&state.player)?;
        #[cfg(windows)]
        if let Some(ds) = &player.directshow {
            ds.action("status", "")?
        }
        let draft = Note::capture(&player, &config, cue)?;
        let needs = player.study.lines.is_empty()
            && !matches!(draft.meta.subtitle_track.as_str(), "no" | "");
        (draft, needs)
    };
    if config.pause_on_mark {
        room::handle(&state, "pause", "")?
    }
    if let Some(ms) = opts.instant.filter(|_| opts.force) {
        if draft.meta.media_duration_ms != 0 && ms >= draft.meta.media_duration_ms {
            return Err("无效的影片时间".into());
        }
        if explicit {
            if draft.meta.sentence_start_ms.is_some_and(|start| ms < start)
                || draft.meta.sentence_end_ms.is_some_and(|end| ms >= end)
            {
                return Err("字幕时间已变化，请重新选择".into());
            }
        } else {
            draft.meta.subtitle_ms = Some(ms.saturating_add_signed(-draft.meta.subtitle_delay_ms));
            draft.meta.sentence_start_ms = None;
            draft.meta.sentence_end_ms = None;
            draft.meta.source_method = "manual".into();
            draft.meta.subtitle_raw.clear();
            draft.quote.clear();
            draft.translation.clear();
        }
        draft.meta.timestamp_ms = ms;
        draft.meta.timestamp_display = vault::time(ms);
        draft.meta.frame_ms = Some(ms);
    }
    let writer = db.clone();
    let ((n, duplicate), retry) = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        if needs_cues {
            if let Some(line) = media::captured_line(&draft) {
                draft.apply_line(&line, explicit)?
            }
        }
        draft.meta.identify();
        // The old note shown for a duplicate may be monolingual or edited.
        // A deliberate second capture must use the newly requested subtitle
        // and frame even if playback continued while the prompt was open.
        let m = &draft.meta;
        let cue = (!m.subtitle_raw.is_empty()).then(|| {
            json!({
                "path":m.media_path, "sid":m.subtitle_track,
                "start":m.subtitle_ms, "text":m.subtitle_raw
            })
        });
        let retry = json!({"cue":cue,"instant":m.timestamp_ms});
        let v = lock(&writer)?;
        Ok((persist(&v, draft, opts)?, retry))
    })
    .await
    .map_err(err)??;
    if !duplicate {
        room::publish(&app, &n, !correcting);
        let copy = n.clone();
        tauri::async_runtime::spawn_blocking(move || prepare(app, db, copy, config));
    }
    Ok(json!({"note":n,"duplicate":duplicate,"retry":duplicate.then_some(retry)}))
}

#[tauri::command]
pub async fn recognize_local(app: AppHandle, state: Shared<'_>, id: String) -> Result<Note> {
    let db = state.vault()?;
    let saved = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let (mut c, n) = {
            let v = lock(&db)?;
            (v.config.clone(), v.read(&id)?)
        };
        if !n.quote.is_empty() {
            return Err("已有原句，请在笔记本中校对".into());
        }
        c.asr_mode = "local".into();
        vault::locations::require_source(&n)?;
        let quote = media::asr(&c, &n)?;
        let v = lock(&db)?;
        let mut latest = v.read(&id)?;
        if latest.meta.frame_image != n.meta.frame_image
            || !latest.quote.is_empty()
            || latest.meta.verified
        {
            return Err("笔记已变化，已保留当前原句".into());
        }
        latest.quote = quote;
        latest.meta.source_method = "asr".into();
        v.save(latest)
    })
    .await
    .map_err(err)??;
    room::publish(&app, &saved, false);
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(id: &str, start: u64) -> Note {
        let mut n = Note::default();
        n.meta.id = id.to_owned();
        n.meta.media_path = "movie.mkv".into();
        n.meta.frame_image = format!("assets/{id}_frame.jpg");
        n.meta.timestamp_ms = start + 200;
        n.apply_line(
            &crate::media::Cue {
                start,
                end: start + 4700,
                text: "We made it just in time.\n我们正好赶上了。".into(),
            }
            .into(),
            false,
        )
        .unwrap();
        n
    }
    #[test]
    fn dedup_override_and_retarget() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault::Vault::open(dir.path().to_owned()).unwrap();
        let (a, dup) = persist(&v, note("a", 223), MarkOptions::default()).unwrap();
        assert!(!dup);
        assert_eq!(a.translation, "我们正好赶上了。");
        assert_eq!(media::sentence_range(&a), Some((103, 5083)));
        let mut b = note("b", 223);
        b.meta.timestamp_ms = 2700;
        assert!(persist(&v, b.clone(), MarkOptions::default()).unwrap().1);
        assert!(
            !persist(
                &v,
                b,
                MarkOptions {
                    force: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .1
        );
        let (updated, _) = persist(
            &v,
            note("c", 5223),
            MarkOptions {
                correct: Some(["a".into(), a.rev]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(updated.meta.id, "a");
        assert_ne!(updated.meta.frame_image, a.meta.frame_image);
        assert_eq!(v.list(&json!({})).unwrap().len(), 2);
    }
}
