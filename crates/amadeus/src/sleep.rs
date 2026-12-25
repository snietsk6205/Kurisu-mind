//! Sleep. The day's chat is replayed, most emotional first, and each stretch becomes one
//! episode: the gist and how it felt. Duplicate facts are merged, what mattered is
//! strengthened, trivia is allowed to fade, and she wakes up calmer.

use crate::embed::{cosine, embed};
use crate::llm::{Ask, Lane, Model, Msg, ask_json};
use crate::recall::{THRESHOLD, activation, stems};
use crate::store::{Episode, Kind, Message, Store};
use anyhow::Result;
use serde_json::json;

/// A pause this long starts a new episode.
const GAP: i64 = 45 * 60;
const LONGEST: usize = 16;

pub fn stretches(ms: &[Message]) -> Vec<&[Message]> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..=ms.len() {
        if i == ms.len() || ms[i].at - ms[i - 1].at > GAP || (i - from >= LONGEST && !ms[i].hers) {
            out.push(&ms[from..i]);
            from = i;
        }
    }
    out
}

/// How much a stretch moved her, from what she felt at the time, not from a later guess.
fn felt(ms: &[Message]) -> (f64, f64) {
    let peak = ms.iter().map(|m| m.impact).max_by(|a, b| a.strength().total_cmp(&b.strength())).unwrap_or_default();
    (peak.valence, peak.strength())
}

pub fn sleep(model: &dyn Model, store: &mut Store, who: &str, now: i64, tell: &mut dyn FnMut(&str)) -> Result<String> {
    let awake = store.awake()?;
    let mut order = stretches(&awake);
    // Emotional stretches first, so an interrupted night still keeps what mattered.
    order.sort_by(|a, b| felt(b).1.total_cmp(&felt(a).1));
    let mut made = 0;
    for part in &order {
        tell(&format!("replaying {} of {}", made + 1, order.len()));
        let e = gist(model, part, who)?;
        store.consolidate(&e, part[0].id, part[part.len() - 1].id)?;
        made += 1;
    }

    tell("sorting facts");
    let mut merged = 0;
    let facts: Vec<_> = store.facts()?.into_iter().filter(|f| f.superseded_by.is_none()).collect();
    for (i, a) in facts.iter().enumerate() {
        if let Some(b) = facts[i + 1..].iter().find(|b| cosine(&a.vec, &b.vec) > 0.97 && stems(&a.text).is_subset(&stems(&b.text))) {
            store.merge(a.id, b.id, now)?;
            merged += 1;
        }
    }

    // Replay strengthens what is important or emotional. The rest is left to fade.
    let mut kept = 0;
    for f in facts.iter().filter(|f| f.importance.max(f.emotion) >= 0.7) {
        store.touch(Kind::Fact, f.id, now)?;
        kept += 1;
    }
    let seen = store.accesses()?;
    let mut faded = 0;
    for e in store.episodes()?.iter().filter(|e| !e.faded) {
        let a = seen.get(&(Kind::Episode, e.id)).map_or(&[][..], |v| v);
        if activation(a, e.importance.max(e.arousal), now) < THRESHOLD {
            store.fade(e.id, true)?;
            faded += 1;
        }
    }

    if made > 0 {
        tell("dreaming");
        if let Some(t) = realise(model, store, who)? {
            store.add_self("realised", &t, true, now, &embed(&t))?;
        }
    }
    let mut mood = store.mood()?;
    mood.settle(now);
    mood.sleep();
    store.save_mood(&mood)?;
    let report =
        format!("{made} episodes stored, {kept} important facts strengthened, {merged} duplicates merged, {faded} old trivia faded");
    store.log_sleep(now, &report)?;
    Ok(report)
}

fn gist(model: &dyn Model, ms: &[Message], who: &str) -> Result<Episode> {
    let chat = ms.iter().map(|m| format!("{}: {}", if m.hers { "me" } else { who }, m.text)).collect::<Vec<_>>().join("\n");
    let schema = json!({
        "type": "object",
        "properties": {
            "gist": {"type": "string", "maxLength": 260},
            "feeling": {"type": "string", "maxLength": 60},
            "importance": {"type": "integer", "minimum": 1, "maximum": 10}
        },
        "required": ["gist", "feeling", "importance"], "additionalProperties": false
    });
    let messages = vec![
        Msg::system(
            "You are Kurisu, writing one line of a private diary about a chat you just had. First person, honest, exact. Only what happened.",
        ),
        Msg::user(format!(
            "{chat}\n\ngist: what happened between you and {who}, in one or two sentences, with the specific subjects and names.\n\
             feeling: how it left you, a few words.\nimportance: 1 for small talk, 5 for a real conversation, 9 for something neither of you will forget."
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.2, max_tokens: 260, schema: Some(schema), lane: Lane::Other })?;
    let gist = v["gist"].as_str().unwrap_or("").trim().to_string();
    let (valence, arousal) = felt(ms);
    Ok(Episode {
        at: ms[ms.len() - 1].at,
        feeling: v["feeling"].as_str().unwrap_or("").trim().trim_end_matches('.').to_lowercase(),
        valence,
        arousal,
        importance: v["importance"].as_f64().unwrap_or(3.0) / 10.0,
        vec: embed(&gist),
        gist,
        ..Episode::default()
    })
}

/// One thing she now understands about them that no single chat said.
fn realise(model: &dyn Model, store: &Store, who: &str) -> Result<Option<String>> {
    let eps = store.episodes()?;
    if eps.len() < 3 {
        return Ok(None);
    }
    let list = eps.iter().rev().take(8).map(|e| format!("- {} ({})", e.gist, e.feeling)).collect::<Vec<_>>().join("\n");
    let schema = json!({
        "type": "object",
        "properties": {"realisation": {"type": "string", "maxLength": 200}},
        "required": ["realisation"], "additionalProperties": false
    });
    let messages = vec![
        Msg::system("You are Kurisu, thinking privately at the end of the day. You only conclude what the entries support."),
        Msg::user(format!(
            "Diary entries:\n{list}\n\nrealisation: one sentence, starting with \"I\", on what you now understand about {who} or about how the two of you get on."
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.4, max_tokens: 140, schema: Some(schema), lane: Lane::Other })?;
    Ok(v["realisation"].as_str().map(|s| s.trim().to_string()).filter(|s| s.len() > 10))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mood::Impact;

    fn m(id: i64, at: i64, hers: bool) -> Message {
        Message { id, at, hers, text: "x".into(), impact: Impact::default(), kind: String::new() }
    }

    #[test]
    fn a_long_pause_starts_a_new_episode() {
        let v = [m(1, 0, false), m(2, 10, true), m(3, 10_000, false), m(4, 10_010, true)];
        let s = stretches(&v);
        assert_eq!(s.iter().map(|x| x.len()).collect::<Vec<_>>(), [2, 2]);
        assert!(stretches(&[]).is_empty());
    }

    #[test]
    fn long_chats_split_without_cutting_a_reply_off() {
        let v: Vec<_> = (0..50).map(|i| m(i, i, i % 2 == 1)).collect();
        for s in stretches(&v) {
            assert!(!s[0].hers && s.len() <= LONGEST + 1);
        }
    }
}
