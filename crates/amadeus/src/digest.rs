//! From words to facts. After she has replied, she works out what she was just told, and
//! whether it changes something she already knew.

use crate::embed::{cosine, embed};
use crate::llm::{Ask, Lane, Model, Msg, ask_json};
use crate::mood::Mood;
use crate::recall::{Query, recall, stems};
use crate::store::{Fact, Kind, Message, Store};
use anyhow::Result;
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// Is there anything in this message to learn?
pub fn worth_reading(m: &Message) -> bool {
    let t = m.text.trim();
    let lower = format!(" {} ", t.to_lowercase().replace(|c: char| !c.is_alphanumeric() && c != '\'', " "));
    let about_them = [" i ", " i'm ", " im ", " i've ", " i'd ", " my ", " mine ", " me ", " we ", " our ", " we're ", " us "]
        .iter()
        .any(|w| lower.contains(w));
    let only_asks = t.ends_with('?') && !t[..t.len() - 1].contains(['.', '!', '?', ',', ';', ':']);
    about_them && !only_asks && t.split_whitespace().count() >= 2 && !matches!(m.kind.as_str(), "ask_memory" | "maths")
}

const NOTES: &str = "\
You keep exact notes about a person from what they write. You only write down what they state. You never guess or add. List each fact they state about their own life: people, pets, places, work, study, health, plans, tastes, history. Not questions, jokes, greetings, insults, thanks or remarks to you. Often the list is empty.
topic: two or three words, like \"cat's name\".
fact: one full sentence about the person that makes sense alone, using their name, with every name, number and detail. Never write that they said it or when they said it. Replace words like \"tomorrow\" with the date.
importance: 1 for trivia that won't matter next week, 5 for ordinary facts about someone's life, 8 or more for family, health, losses and big goals.
relation: changes_old_note if this makes an old note untrue now, same_as_old_note if an old note already says it, otherwise new.
old_note: that note's number, or 0.";

pub struct Learned {
    pub text: String,
    pub instead_of: Option<String>,
}

pub fn digest(model: &dyn Model, store: &mut Store, m: &Message, before: Option<&str>, who: &str, now: i64) -> Result<Vec<Learned>> {
    if !worth_reading(m) {
        store.learn(m.id, &[], &[], now)?;
        return Ok(vec![]);
    }
    let known = recall(store, &Query { text: &m.text, vec: &embed(&m.text), mood: &Mood::default(), now }, 6, 0)?;
    let everything = recall(store, &Query { text: &m.text, vec: &embed(&m.text), mood: &Mood::default(), now }, 60, 0)?;
    let ids: Vec<i64> = known.iter().map(|k| k.id).collect();
    let list = if known.is_empty() {
        "(nothing yet)".to_string()
    } else {
        known.iter().enumerate().map(|(i, k)| format!("{}. {}", i + 1, k.text)).collect::<Vec<_>>().join("\n")
    };
    let schema = json!({
        "type": "object",
        "properties": {"facts": {"type": "array", "maxItems": 5, "items": {
            "type": "object",
            "properties": {
                "topic": {"type": "string", "maxLength": 40},
                "fact": {"type": "string", "maxLength": 200},
                "importance": {"type": "integer", "minimum": 1, "maximum": 10},
                "old_note": {"type": "integer", "minimum": 0, "maximum": ids.len()},
                "relation": {"type": "string", "enum": ["new", "changes_old_note", "same_as_old_note"]}
            },
            "required": ["topic", "fact", "importance", "old_note", "relation"],
            "additionalProperties": false
        }}},
        "required": ["facts"],
        "additionalProperties": false
    });
    let context = before.map(|b| format!("(Just before, Kurisu wrote: \"{b}\")\n")).unwrap_or_default();
    let date = crate::mind::date(m.at);
    let messages = vec![
        Msg::system(NOTES),
        Msg::user(format!("The person is {who}. Notes you already have:\n{list}\n\n{context}On {date}, {who} wrote: \"{}\"", m.text)),
    ];
    let told = matches!(m.kind.as_str(), "tells" | "good_news" | "sad") && m.text.split_whitespace().count() >= 4;
    let mut v = Value::Null;
    for temperature in [0.0, 0.6] {
        let ask = Ask { messages: messages.clone(), temperature, max_tokens: 500, schema: Some(schema.clone()), lane: Lane::Other };
        v = ask_json(model, &ask)?;
        // Something was told and nothing noted. Look again.
        if !told || v["facts"].as_array().is_some_and(|f| !f.is_empty()) {
            break;
        }
    }

    let mut add: Vec<(Fact, Option<i64>)> = Vec::new();
    let mut again = Vec::new();
    let mut learned = Vec::new();
    for f in v["facts"].as_array().unwrap_or(&vec![]) {
        let text = plain(f["fact"].as_str().unwrap_or(""), &date);
        if !grounded(&text, &m.text, before.unwrap_or(""), who, &date) || add.iter().any(|(a, _)| a.text == text) {
            continue;
        }
        let vec = embed(&text);
        let old = f["old_note"].as_u64().filter(|n| *n > 0).and_then(|n| known.get(n as usize - 1));
        let near = known.iter().find(|k| same(&k.text, &text));
        if let Some(k) = near {
            again.push(k.id);
            continue;
        }
        let replaces = match f["relation"].as_str() {
            Some("changes_old_note") => old.filter(|o| related(&o.text, &text)).map(|o| o.id),
            Some("same_as_old_note") if old.is_some_and(|o| covers(&o.text, &text)) => {
                again.push(old.unwrap().id);
                continue;
            }
            _ => None,
        };
        // Whatever the model made of it, "not Lyon" settles which note is out of date.
        let replaces = match instead(&m.text, &text, &everything) {
            Some(id) => Some(id),
            None => replaces,
        };
        learned.push(Learned {
            text: text.clone(),
            instead_of: replaces.and_then(|id| everything.iter().chain(&known).find(|k| k.id == id)).map(|k| k.text.clone()),
        });
        let fact = Fact {
            topic: topic(f),
            text,
            quote: m.text.clone(),
            learned: m.at,
            importance: f["importance"].as_f64().unwrap_or(5.0) / 10.0,
            emotion: m.impact.strength(),
            vec,
            ..Fact::default()
        };
        add.push((fact, replaces));
    }
    // Better their own words than nothing at all.
    if told && add.is_empty() && again.is_empty() {
        let text = format!("\"{}\" (their own words)", m.text.trim());
        learned.push(Learned { text: text.clone(), instead_of: None });
        let fact = Fact {
            vec: embed(&m.text),
            text,
            quote: m.text.clone(),
            learned: m.at,
            importance: 0.4,
            emotion: m.impact.strength(),
            ..Fact::default()
        };
        add.push((fact, None));
    }
    store.learn(m.id, &add, &again, now)?;
    Ok(learned)
}

fn topic(f: &Value) -> String {
    f["topic"].as_str().unwrap_or("").trim().to_lowercase()
}

/// "On 25 December 2026, the user stated they live in Lyon." With that in front, every note
/// looks like every other one, and searching them stops working.
fn plain(fact: &str, today: &str) -> String {
    static WRAP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(On \d{1,2} \w+ \d{4}, )?([\w' ]{1,40}? (stated|said|says|mentioned|wrote|reported|noted)( that)? )").unwrap()
    });
    static DATED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^On \d{1,2} \w+ \d{4}, (the user) (is|are|has|have|lives|works|owns)\b").unwrap());
    let fact = fact.trim();
    let bare = WRAP.replace(fact, "");
    let bare = DATED.replace(&bare, "$1 $2");
    // "... is learning the harp on 25 December 2026": the date it was written, not a fact.
    static TODAY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r",? (?:on|as of) (?:(\d{1,2}) (\w+) (\d{4})|(\w+) (\d{1,2}), (\d{4}))\.?$").unwrap());
    let same_day = |c: &regex::Captures| {
        let g = |i: usize| c.get(i).map_or("", |m| m.as_str());
        format!("{}{} {}{} {}{}", g(1), g(5), g(2), g(4), g(3), g(6)) == today
    };
    let bare = match TODAY.captures(&bare) {
        Some(c) if same_day(&c) && !bare.contains(" died") && !bare.contains(" born") => format!("{}.", &bare[..c.get(0).unwrap().start()]),
        _ => bare.to_string(),
    };
    let mut c = bare.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Reject a "fact" that isn't made of what they wrote.
fn grounded(fact: &str, message: &str, before: &str, who: &str, date: &str) -> bool {
    let have = stems(&format!("{message} {before} {who} {date}"));
    let want = stems(fact);
    // What she said gives context, but a fact has to come from them.
    let own = stems(message);
    let new = want.iter().any(|w| own.contains(w) && !stems(who).contains(w));
    !want.is_empty() && new && !fact.contains("Kurisu") && {
        let hit = want
            .iter()
            .filter(|w| {
                have.contains(*w)
                    || have.iter().any(|h| h.len() > 3 && w.len() > 3 && (h.starts_with(w.as_str()) || w.starts_with(h.as_str())))
            })
            .count();
        hit * 2 >= want.len()
    }
}

/// "I live in Grenoble now, not Lyon": the note with Lyon in it is the one that's out of date,
/// even when the model calls the new one unrelated.
fn instead(message: &str, new: &str, known: &[crate::recall::Remembered]) -> Option<i64> {
    static NOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:not|instead of|rather than|any ?more,? not) (?:in |at |the |a |an |my )?(\w{3,})\s*(?:any ?more)?\s*(?:[.,!;]|$)",
        )
        .unwrap()
    });
    let gone = stems(&NOT.captures_iter(message).map(|c| c[1].to_string()).collect::<Vec<_>>().join(" "));
    let (new, person) = (stems(new), stems("the user"));
    let hit = |k: &&crate::recall::Remembered| {
        let old = stems(&k.text);
        gone.iter().any(|w| old.contains(w) && !new.contains(w)) && old.iter().any(|w| new.contains(w) && !person.contains(w))
    };
    known.iter().filter(|k| k.id > 0).find(hit).map(|k| k.id)
}

fn same(a: &str, b: &str) -> bool {
    stems(a) == stems(b)
}

/// Nothing in `new` that `old` didn't already say.
fn covers(old: &str, new: &str) -> bool {
    stems(new).is_subset(&stems(old)) || cosine(&embed(old), &embed(new)) > 0.93
}

fn related(old: &str, new: &str) -> bool {
    cosine(&embed(old), &embed(new)) > 0.3
}

/// Rehearse what was used in a reply.
pub fn rehearse(store: &Store, used: &[(Kind, i64)], now: i64) -> Result<()> {
    used.iter().try_for_each(|(k, id)| store.touch(*k, *id, now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mood::Impact;

    fn msg(text: &str) -> Message {
        Message { id: 1, at: 0, hers: false, text: text.into(), impact: Impact::default(), kind: String::new() }
    }

    #[test]
    fn only_statements_about_their_life_are_digested() {
        for t in [
            "My cat is called Miso",
            "I moved to Lyon last week. Do you like it?",
            "we broke up",
            "Actually, I quit my job",
            "I'm left-handed.",
        ] {
            assert!(worth_reading(&msg(t)), "{t}");
        }
        for t in ["What's my cat called?", "hello there you", "You're wrong about that", "why is the sky blue?"] {
            assert!(!worth_reading(&msg(t)), "{t}");
        }
    }

    #[test]
    fn notes_say_what_is_true_and_not_who_said_it() {
        for (a, b) in [
            ("On 25 December 2026, the user stated they live in Lyon.", "They live in Lyon."),
            ("On 25 December 2026, the user stated that their sister Lina is a nurse.", "Their sister Lina is a nurse."),
            ("On 25 December 2026, the user is reading a book.", "The user is reading a book."),
            ("Sam's exam is on 3 May 2027.", "Sam's exam is on 3 May 2027."),
            ("On 3 May 2027, Sam has an exam.", "On 3 May 2027, Sam has an exam."),
            ("The user's cat is called Miso.", "The user's cat is called Miso."),
        ] {
            assert_eq!(plain(a, ""), b);
        }
        assert_eq!(plain("The user is learning the harp on 25 December 2026.", "25 December 2026"), "The user is learning the harp.");
        assert_eq!(plain("Sam is in year two of law as of December 25, 2026.", "25 December 2026"), "Sam is in year two of law.");
        assert_eq!(plain("Sam's exam is on 3 May 2027.", "25 December 2026"), "Sam's exam is on 3 May 2027.");
    }

    #[test]
    fn a_named_old_fact_is_replaced() {
        let note = |id, text: &str| crate::recall::Remembered {
            kind: Kind::Fact,
            id,
            at: 0,
            text: text.into(),
            before: vec![],
            score: 0.0,
            relevance: 0.0,
        };
        let known = [note(1, "The user lives in Lyon on the fourth floor."), note(2, "The user collects old maps from Lyon.")];
        assert_eq!(instead("I moved! I live in Grenoble now, not Lyon.", "The user lives in Grenoble.", &known), Some(1));
        assert_eq!(instead("I live in Grenoble.", "The user lives in Grenoble.", &known), None);
        assert_eq!(instead("I'm not sure, I play the harp.", "The user plays the harp.", &known), None);
    }

    #[test]
    fn invented_facts_are_rejected() {
        assert!(grounded("Sam's cat is called Miso.", "my cat is called miso", "", "Sam", ""));
        assert!(!grounded("The user's name is Kurisu.", "I'm Sam", "It's Kurisu.", "the user", ""));
        assert!(!grounded("Sam works as a pilot in Norway.", "my cat is called miso", "", "Sam", ""));
    }
}
