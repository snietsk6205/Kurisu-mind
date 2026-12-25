//! Which memories come to mind. Relevance comes from meaning plus shared words, and
//! strength comes from ACT-R's rule: ln(sum of age^-d) over every time it was recalled.
//! Importance and emotion shrink d, so what mattered lasts and trivia fades.

use crate::embed::cosine;
use crate::mood::Mood;
use crate::store::{Episode, Fact, Kind, SelfMemory, Store};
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

/// Words that carry no subject. Left in, "is she ok?" reminds her of every memory with a
/// "she" in it.
const LIGHT: &str = " a an the i im i'm i'd i've you you're your she she's he he's they it it's its we me my him her them his their that \
that's this there there's these those who whose who's which what what's when where why how is isn't are was were be been am do does did don't \
doesn't didn't doing not no and or but so if then than as at by for from in into of off on out over to up with about after before all any some \
every each more most only just even though still same one ones ever never know knows knew like think thinks thought thoughts want wanted get got \
go going goes come came say said tell told have haven't has had can can't could would should will won't make made really real ok anything \
something nothing someone nobody anybody much very too let put until while because here now back way thing things good kind mean must work today \
day time write remember wake read reading words name asked asking hey possible person ";

/// What a message is about, without the small words. A parent has more than one name.
fn subject(s: &str) -> String {
    s.to_lowercase()
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty() && !LIGHT.contains(&format!(" {w} ")))
        .map(|w| match w {
            "dad" | "dad's" | "father's" => "father",
            "mum" | "mom" | "mum's" | "mom's" | "mother's" => "mother",
            w => w.strip_suffix("'s").unwrap_or(w),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What comes to her mind unasked. One shared word and some likeness is enough, or a lot
/// of likeness. An opinion needs more, or she answers every mention of physics with it.
pub fn reminded(own: &[SelfMemory], heard: &str, before: &str, n: usize) -> Vec<(String, bool)> {
    let mut cue = subject(heard);
    // "Is she ok?" is about whatever the last message was about.
    if cue.is_empty() {
        cue = subject(before);
    }
    if cue.is_empty() {
        return vec![];
    }
    let (vec, words) = (crate::embed::embed(&cue), stems(&cue));
    let mut out: Vec<(f32, &SelfMemory)> = own
        .iter()
        .filter_map(|m| {
            let text = subject(&m.text);
            let near = cosine(&vec, &crate::embed::embed(&text));
            let shared = stems(&text).intersection(&words).count();
            let enough = if m.origin == "view" || m.origin == "life" { shared >= 2 && near >= 0.3 } else { shared >= 1 && near >= 0.25 };
            (enough || near >= 0.45).then_some((near + 0.15 * shared as f32, m))
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().take(n).map(|(_, m)| (m.text.clone(), m.private)).collect()
}

/// What in her own life this reminds her of. A name or a rare word she knows counts as much
/// as the meaning, and the strongest memory brings one related memory along with it.
/// `before` is their previous message, a weaker cue, so that "who is he?" still works.
pub fn associate(own: &[SelfMemory], heard: &str, before: &str, n: usize) -> Vec<(String, bool)> {
    let texts: Vec<HashSet<String>> = own.iter().map(|m| stems(&m.text)).collect();
    let rare = |w: &String| {
        let k = texts.iter().filter(|t| t.contains(w)).count() as f64;
        (1.0 + (own.len() as f64 + 1.0) / (k + 1.0)).ln()
    };
    let cue = |text: &str| {
        let (vec, words) = (crate::embed::embed(text), stems(text));
        let idf: HashMap<String, f64> = words.iter().map(|w| (w.clone(), rare(w))).collect();
        own.iter()
            .enumerate()
            .map(|(i, m)| {
                let shared = if words.is_disjoint(&texts[i]) { 0.0 } else { overlap(&words, &m.text, &idf) };
                f64::from(cosine(&vec, &m.vec)).max(0.0) * 0.7 + 0.6 * shared
            })
            .collect::<Vec<_>>()
    };
    let now = cue(heard);
    let earlier = if before.is_empty() { vec![0.0; own.len()] } else { cue(before) };
    let mut order: Vec<(f64, usize)> = (0..own.len()).map(|i| (now[i].max(0.6 * earlier[i]), i)).filter(|x| x.0 >= 0.12).collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    order.truncate(n);
    if let Some(&(_, top)) = order.first() {
        let next = (0..own.len())
            .filter(|i| !order.iter().any(|o| o.1 == *i))
            .map(|i| (f64::from(cosine(&own[top].vec, &own[i].vec)), i))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        order.extend(next.filter(|x| x.0 >= 0.45));
    }
    order.into_iter().map(|(_, i)| (own[i].text.clone(), own[i].private)).collect()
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
    fn she_is_reminded_by_subjects_not_by_small_words() {
        let m = |text: &str, origin: &str| SelfMemory { id: 0, origin: origin.into(), text: text.into(), private: false, vec: embed(text) };
        let own = [
            m("My favourite sweet thing is pudding. I get territorial about it.", "canon"),
            m("Hiyajo Maho is my senior at the institute. She's better than she thinks she is.", "canon"),
            m("Being the youngest everywhere was lonely.", "canon"),
            m("No. Each proposal I know of needs something that ordinary physics forbids.", "view"),
        ];
        let first = |heard: &str, before: &str| reminded(&own, heard, before, 4).first().map(|x| x.0.clone()).unwrap_or_default();
        assert!(first("someone ate my pudding at work", "").contains("pudding"));
        assert!(first("i bet Maho is the smart one", "").contains("Maho"));
        assert!(first("is she ok?", "what's Maho like?").contains("Maho"));
        for quiet in ["bored", "women can't do physics", "is she ok?", "my grandma asked me who i was"] {
            assert_eq!(first(quiet, ""), "", "{quiet}");
        }
    }

    #[test]
    fn her_own_life_comes_to_mind_by_name_and_by_meaning() {
        use crate::persona::{Line, seed};
        let life = |l| {
            let s = Store::in_memory();
            seed(&s, l, 0).unwrap();
            s.selves().unwrap()
        };
        let (lab, backup) = (life(Line::Lab), life(Line::Amadeus));
        let finds = |own: &[SelfMemory], q: &str, before: &str, want: &str| {
            [associate(own, q, before, 4), reminded(own, q, before, 4)].iter().all(|l| l.iter().any(|m| m.0.contains(want)))
        };
        for (q, want) in [
            ("who's Okabe?", "Okabe"),
            ("tell me about Mayuri", "Mayuri"),
            ("have you ever been to Akihabara?", "Akihabara"),
            ("is time travel possible?", "time travel"),
            ("what happened between you and your father?", "father"),
        ] {
            assert!(finds(&lab, q, "", want), "{q}: {:?}", reminded(&lab, q, "", 4));
        }
        assert!(finds(&lab, "what's he like?", "who's Okabe?", "Okabe"));
        assert!(finds(&backup, "is time travel possible?", "", "isn't possible"));
        assert!(associate(&backup, "who's Okabe?", "", 4).iter().all(|m| !m.0.contains("Okabe")));
        assert!(reminded(&lab, "my bus was late", "", 4).is_empty(), "small talk brings up nothing");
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
