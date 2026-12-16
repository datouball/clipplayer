//! Offline, read-only lookup. The compressed table is linked into both builds.
use crate::{err, Result};
use flate2::read::GzDecoder;
use serde::Serialize;
use std::{io::Read, sync::LazyLock};

struct Dictionary {
    text: String,
    rows: Vec<usize>,
}

static WORDS: LazyLock<Dictionary> = LazyLock::new(|| {
    let mut text = String::new();
    GzDecoder::new(&include_bytes!("../data/english.tsv.gz")[..])
        .read_to_string(&mut text)
        .expect("bundled ECDICT table");
    let rows = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    Dictionary { text, rows }
});

#[derive(Serialize, Debug)]
pub struct Definition {
    term: String,
    phonetic: String,
    meaning: String,
}

fn exact(key: &str) -> Option<Definition> {
    let dict = &*WORDS;
    let row = |offset: usize| dict.text[offset..].split_once('\n').unwrap().0;
    let i = dict.rows[..dict.rows.len() - 1]
        .binary_search_by(|&offset| row(offset).split_once('\t').unwrap().0.cmp(key))
        .ok()?;
    let mut fields = row(dict.rows[i]).split('\t');
    let term = fields.next()?.into();
    let phonetic = fields.next()?.into();
    let meaning = fields.next()?;
    let lemma = fields.next()?;
    if !lemma.is_empty() {
        return exact(lemma);
    }
    Some(Definition {
        term,
        phonetic,
        meaning: meaning.into(),
    })
}

fn word(key: &str) -> Option<Definition> {
    exact(key).or_else(|| {
        if let Some(stem) = key.strip_suffix("'s") {
            return exact(stem);
        }
        // Try the lemma of a phrasal verb, e.g. "figured out".
        let (verb, rest) = key.split_once(' ')?;
        let lemma = exact(verb)?;
        if lemma.term != verb {
            return exact(&format!("{} {rest}", lemma.term));
        }
        None
    })
}

fn query(term: &str) -> Vec<Definition> {
    let key = term
        .trim_matches(|c: char| !c.is_ascii_alphabetic())
        .replace(['‘', '’'], "'")
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(hit) = word(&key) {
        return vec![hit];
    }
    // Never present the individual glosses as a translation of the phrase.
    key.split_whitespace()
        .take(12)
        .filter_map(|s| word(s.trim_matches(|c: char| !c.is_ascii_alphabetic())))
        .collect()
}

#[tauri::command]
pub async fn lookup(term: String) -> Result<Vec<Definition>> {
    tauri::async_runtime::spawn_blocking(move || query(&term))
        .await
        .map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_english_and_phrases() {
        assert!(WORDS.rows.len() > 50_000);
        assert_eq!(
            query("  Just \n in  TIME! ")[0].meaning,
            "正好赶上；恰好来得及"
        );
        for key in [
            "I’m",
            "we",
            "made",
            "it",
            "look at",
            "hits",
            "water",
            "get away with",
            "fantastic",
            "apples",
            "studying",
        ] {
            assert!(!query(key)[0].meaning.is_empty(), "{key}");
        }
        assert_eq!(query("purple banana water").len(), 3);
        assert!(query("qqxyzlkot").is_empty());
    }
}
