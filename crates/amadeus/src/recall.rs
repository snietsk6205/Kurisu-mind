//! Which memories come to mind. Relevance comes from meaning plus shared words, and
//! strength comes from ACT-R's rule: ln(sum of age^-d) over every time it was recalled.
//! Importance and emotion shrink d, so what mattered lasts and trivia fades.

use crate::embed::cosine;
use crate::mood::Mood;
use crate::store::{Episode, Fact, Kind, Store};
use anyhow::Result;
use std::collections::{HashMap, HashSet};

/// Below this strength a memory only returns if the cue is very good.
pub const THRESHOLD: f64 = -2.6;

pub fn activation(accesses: &[i64], durability: f64, now: i64) -> f64 {
    let d = 0.5 * (1.0 - 0.75 * durability.clamp(0.0, 1.0));
    let sum: f64 = accesses.iter().map(|t| (1.0 + (now - t).max(0) as f64 / 3600.0).powf(-d)).sum();
    if sum > 0.0 { sum.ln() } else { f64::NEG_INFINITY }
}

pub fn strength(accesses: &[i64], durability: f64, now: i64) -> f64 {
    1.0 / (1.0 + (-(activation(accesses, durability, now) - THRESHOLD) / 0.4).exp())
}

#[derive(Debug, Clone)]
pub struct Remembered {
    pub kind: Kind,
    pub id: i64,
    pub at: i64,
    pub text: String,
    /// Older versions of the same fact, newest first: (text, until).
    pub before: Vec<(String, i64)>,
    pub score: f64,
    pub relevance: f64,
}

const STOP: &[&str] = &[
    "the", "a", "an", "is", "are", "was", "were", "do", "does", "did", "i", "my", "me", "you", "your", "to", "of", "in", "on", "at", "and",
    "or", "it", "its", "s", "m", "what", "which", "who", "where", "when", "how", "why", "that", "this", "for", "with", "have", "has",
    "had", "be", "been", "user", "they", "their", "them", "about", "t", "d", "ve", "re", "ll", "not", "again", "still", "remember", "know",
    "tell", "told", "said", "called", "name", "really", "just", "so", "if", "as", "from",
];

/// Content words, crudely stemmed, for exact matches that embeddings blur (names, dates).
pub fn stems(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(|w| {
            for suffix in ["ing", "ies", "ed", "es", "s", "y"] {
                if w.chars().count() > suffix.len() + 2 && w.ends_with(suffix) {
                    return w[..w.len() - suffix.len()].to_string();
                }
            }
            w.to_string()
        })
        .collect()
}

fn overlap(q: &HashSet<String>, text: &str, idf: &HashMap<String, f64>) -> f64 {
    let total: f64 = q.iter().map(|w| idf.get(w).copied().unwrap_or(3.0)).sum();
    let hit: f64 = stems(text).intersection(q).map(|w| idf.get(w).copied().unwrap_or(3.0)).sum();
    if total > 0.0 { hit / total } else { 0.0 }
}

pub struct Query<'a> {
    pub text: &'a str,
    pub vec: &'a [f32],
    pub mood: &'a Mood,
    pub now: i64,
}

/// The history of a current fact, newest first.
pub fn history(all: &[Fact], id: i64) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    let mut todo = vec![id];
    while let Some(cur) = todo.pop() {
        for f in all.iter().filter(|f| f.superseded_by == Some(cur)) {
            out.push((f.text.clone(), f.superseded_at.unwrap_or(f.learned)));
            todo.push(f.id);
        }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.1));
    out
}

pub fn recall(store: &Store, q: &Query, facts: usize, episodes: usize) -> Result<Vec<Remembered>> {
    let all = store.facts()?;
    let eps = store.episodes()?;
    let seen = store.accesses()?;
    let words = stems(q.text);

    let docs: Vec<HashSet<String>> = all.iter().map(|f| stems(&f.text)).chain(eps.iter().map(|e| stems(&e.gist))).collect();
    let idf: HashMap<String, f64> = words
        .iter()
        .map(|w| {
            let n = docs.iter().filter(|d| d.contains(w)).count() as f64;
            (w.clone(), (1.0 + (docs.len() as f64 + 1.0) / (n + 1.0)).ln())
        })
        .collect();

    let judge = |kind: Kind, id: i64, vec: &[f32], text: &str, importance: f64, emotion: f64, valence: f64| {
        let relevance = f64::from(cosine(q.vec, vec)).max(0.0) * 0.75 + 0.45 * overlap(&words, text, &idf);
        let s = strength(seen.get(&(kind, id)).map_or(&[][..], |v| v), importance.max(emotion), q.now);
        // A feeling tilts recall towards memories that share it, a little.
        let same_mood = (valence * q.mood.valence).max(0.0);
        let score = relevance + 0.12 * importance + 0.12 * s + 0.06 * same_mood;
        (relevance, s, score)
    };

    let mut f_out: Vec<Remembered> = Vec::new();
    for f in all.iter().filter(|f| f.superseded_by.is_none()) {
        let before = history(&all, f.id);
        // An old value is a cue too: "what happened to Miso?" should find the cat.
        let text = before.iter().fold(format!("{} {}", f.topic, f.text), |t, b| t + " " + &b.0);
        let (relevance, s, score) = judge(Kind::Fact, f.id, &f.vec, &text, f.importance, f.emotion, 0.0);
        if s >= 0.5 || relevance >= 0.55 {
            f_out.push(Remembered { kind: Kind::Fact, id: f.id, at: f.learned, text: f.text.clone(), before, score, relevance });
        }
    }
    let mut e_out: Vec<Remembered> = Vec::new();
    for e in &eps {
        let (relevance, s, score) = judge(Kind::Episode, e.id, &e.vec, &e.gist, e.importance, e.arousal, e.valence);
        if (s >= 0.5 && !e.faded && relevance >= 0.2) || relevance >= 0.6 {
            e_out.push(Remembered { kind: Kind::Episode, id: e.id, at: e.at, text: describe(e), before: vec![], score, relevance });
        }
    }
    let top = |v: &mut Vec<Remembered>, n: usize| {
        v.sort_by(|a, b| b.score.total_cmp(&a.score));
        v.truncate(n);
    };
    top(&mut f_out, facts);
    top(&mut e_out, episodes);
    f_out.append(&mut e_out);
    Ok(f_out)
}

fn describe(e: &Episode) -> String {
    if e.feeling.is_empty() { e.gist.clone() } else { format!("{} (I felt {})", e.gist, e.feeling) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::embed;

    const DAY: i64 = 86_400;

    fn learn(s: &mut Store, text: &str, importance: f64, at: i64, replaces: Option<i64>) -> i64 {
        let m = s.add_message(at, false, text).unwrap();
        let f = Fact { text: text.into(), learned: at, importance, vec: embed(text), ..Fact::default() };
        s.learn(m, &[(f, replaces)], &[], at).unwrap()[0]
    }

    fn ask(s: &Store, q: &str, now: i64, n: usize) -> Vec<Remembered> {
        recall(s, &Query { text: q, vec: &embed(q), mood: &Mood::default(), now }, n, 3).unwrap()
    }

    #[test]
    fn important_memories_last_and_trivia_fades() {
        let mut s = Store::in_memory();
        learn(&mut s, "Sam's mother died last spring", 0.95, 0, None);
        learn(&mut s, "Sam ate toast this morning", 0.1, 0, None);
        assert_eq!(ask(&s, "tell me about today", 3600, 9).len(), 2, "both are there at first");
        let later = ask(&s, "tell me about today", 60 * DAY, 9);
        assert_eq!(later.len(), 1);
        assert!(later[0].text.contains("mother"));
        assert_eq!(ask(&s, "tell me about today", 700 * DAY, 9).len(), 1, "two years later it is still there");
    }

    #[test]
    fn being_recalled_keeps_a_memory_alive() {
        let once = strength(&[0], 0.3, 40 * DAY);
        let often = strength(&[0, 5 * DAY, 15 * DAY, 30 * DAY], 0.3, 40 * DAY);
        assert!(often > once + 0.2, "{once} {often}");
    }

    #[test]
    fn the_new_fact_wins_and_carries_the_old_one() {
        let mut s = Store::in_memory();
        let a = learn(&mut s, "Sam's cat is called Miso", 0.6, 0, None);
        learn(&mut s, "Sam's cat is called Taro", 0.6, DAY, Some(a));
        for q in ["what's my pet's name?", "whatever happened to Miso?"] {
            let r = ask(&s, q, 2 * DAY, 3);
            assert_eq!(r.len(), 1);
            assert!(r[0].text.contains("Taro"));
            assert_eq!(r[0].before[0], ("Sam's cat is called Miso".to_string(), DAY));
        }
    }

    #[test]
    fn different_words_still_find_the_fact() {
        let mut s = Store::in_memory();
        for t in [
            "Sam's sister Lina is a nurse",
            "Sam plays the oud",
            "Sam hates coriander",
            "Sam drives an old green Fiat",
            "Sam is training for a half marathon",
            "Sam lives on the fourth floor without a lift",
        ] {
            learn(&mut s, t, 0.5, 0, None);
        }
        for (q, want) in [
            ("What does my sibling do for a living?", "nurse"),
            ("Which herb can't I stand?", "coriander"),
            ("What race am I preparing for?", "marathon"),
            ("What car have I got?", "Fiat"),
        ] {
            assert!(ask(&s, q, 60, 3).iter().any(|r| r.text.contains(want)), "{q}");
        }
    }
}
