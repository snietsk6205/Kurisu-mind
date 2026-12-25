//! What goes on before she answers: what is this, what does it do to me, what do I
//! remember, what do I think, what do I hold back. Then, if they asked about something
//! they told her, a separate check of whether she really knows it. Familiarity isn't
//! knowledge, for people or for models.

use crate::appraise::Kind;
use crate::calc::{self, Sum};
use crate::llm::{Ask, Model, Msg, ask_json};
use crate::recall::{Remembered, stems};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Thought {
    pub kind: String,
    pub strength: u8,
    /// What the message does to her.
    pub feeling: String,
    /// What came to mind.
    pub remembered: Vec<String>,
    /// What she really thinks.
    pub thought: String,
    /// What she won't say.
    pub hold_back: String,
    /// What she will say.
    pub point: String,
    pub sum: Option<String>,
    /// None: they didn't ask about something she'd have been told.
    pub knows: Option<bool>,
    pub answer: Option<String>,
}

fn schema() -> Value {
    let kinds: Vec<String> = Kind::ALL.iter().map(|k| k.key()).collect();
    json!({
        "type": "object",
        "properties": {
            "kind": {"type": "string", "enum": kinds},
            "strength": {"type": "integer", "enum": [1, 2, 3]},
            "feeling": {"type": "string", "maxLength": 80},
            "thought": {"type": "string", "maxLength": 220},
            "hold_back": {"type": "string", "maxLength": 140},
            "sum": {"type": "string", "maxLength": 80},
            "point": {"type": "string", "maxLength": 260}
        },
        "required": ["kind", "strength", "feeling", "thought", "hold_back", "sum", "point"],
        "additionalProperties": false
    })
}

const GUIDE: &str = "\
Before you answer, notice what goes on in your head. Private, nobody sees it. Fill in the JSON:
kind: what their last message mainly is. greeting, goodbye, small_talk, joke (or teasing in fun), nickname (they only call you a silly name), insult (meant to hurt), argument (they claim something you can dispute), apology, thanks, compliment (praise for you), affection (love, romance), sad (they're hurting, stressed or failed at something), crisis (they may harm themselves), good_news, science (a question about how the world works), maths, ask_memory (they ask for a fact about themselves that they'd have told you), ask_her (a question about you), sincere_ai (they sincerely ask if you're an AI), tells (they tell you something about their life), advice (they ask what to do).
strength: 1 mild, 2 clear, 3 strong.
feeling: what it does to you, a few honest words.
thought: what you really think, one sentence. If it's a factual question, the correct answer and why. Be accurate, and if you don't know, say so.
hold_back: the thing you won't say out loud.
sum: if it needs arithmetic, the whole calculation as one expression, like (12*4)/3. Otherwise empty.
point: the one specific thing your reply should say. Concrete and yours, not a summary of what they said. Never invent facts about them.";

pub struct Setting<'a> {
    /// System prompt and chat so far, ending with their new message.
    pub history: &'a [Msg],
    pub heard: &'a str,
    pub scene: &'a str,
}

/// Attach private notes to the last message. The shared prefix stays identical between
/// thinking and speaking, so the server can reuse its work.
pub fn with_notes(history: &[Msg], notes: &str) -> Vec<Msg> {
    let mut m = history.to_vec();
    if let Some(last) = m.last_mut() {
        last.text = format!("{}\n\n[{notes}]", last.text);
    }
    m
}

pub fn think(model: &dyn Model, s: &Setting, reflex: Option<Kind>) -> Result<(Kind, Thought, Option<Sum>)> {
    let messages = with_notes(s.history, &format!("{}\n\n{GUIDE}", s.scene));
    let v = ask_json(model, &Ask { messages, temperature: 0.6, max_tokens: 320, schema: Some(schema()) })?;
    let str = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let read = Kind::parse(&str("kind")).unwrap_or(Kind::SmallTalk);
    let kind = settle(reflex, read);
    // Her own arithmetic never counts. Only an expression worked out in Rust does.
    let sum = calc::find(s.heard).or_else(|| {
        let e = str("sum");
        let digits = |t: &str| t.chars().any(|c| c.is_ascii_digit());
        (digits(&e) && digits(s.heard)).then(|| calc::eval(&e).map(|value| Sum { expr: e, value })).flatten()
    });
    let sum = sum.filter(|_| matches!(kind, Kind::Maths | Kind::Science | Kind::Advice | Kind::Argument | Kind::Joke));
    let t = Thought {
        kind: kind.key(),
        strength: v["strength"].as_u64().unwrap_or(1) as u8,
        feeling: str("feeling"),
        thought: str("thought"),
        hold_back: str("hold_back"),
        point: str("point"),
        sum: sum.as_ref().map(|s| format!("{} = {}", s.expr, s.answer())),
        ..Thought::default()
    };
    Ok((kind, t, sum))
}

/// Combine the fast reading with the slow one.
fn settle(reflex: Option<Kind>, read: Kind) -> Kind {
    match (reflex, read) {
        // Missing these would be worse than being wrong about them.
        (Some(k @ (Kind::Crisis | Kind::SincereAi | Kind::Maths)), _) => k,
        // The rule sees a question about them. The model may see that it's really about something else.
        (Some(Kind::AskMemory), Kind::Advice | Kind::Science | Kind::AskHer | Kind::Joke | Kind::Sad) => read,
        (Some(Kind::Apology), Kind::Sad | Kind::Joke | Kind::Insult) => read,
        (Some(k), _) => k,
        (None, k) => k,
    }
}

pub enum Knowing {
    Yes(String),
    No,
}

/// Does memory really answer this question? The model points at notes, and the code
/// checks that the answer is made of words that are in them.
pub fn check(model: &dyn Model, question: &str, context: &str, notes: &[Remembered], now: i64) -> Result<Knowing> {
    if notes.is_empty() {
        return Ok(Knowing::No);
    }
    let list = notes.iter().enumerate().map(|(i, m)| format!("{}. {}", i + 1, line(m, now))).collect::<Vec<_>>().join("\n");
    let schema = json!({
        "type": "object",
        "properties": {
            "asked_for": {"type": "string", "maxLength": 100},
            "note": {"type": "integer", "minimum": 0, "maximum": notes.len()},
            "note_states_it": {"type": "boolean"},
            "answer": {"type": "string", "maxLength": 160}
        },
        "required": ["asked_for", "note", "note_states_it", "answer"],
        "additionalProperties": false
    });
    let messages = vec![
        Msg::system("You check notes. You only report what a note states. You never guess, and a note on a related subject is not an answer."),
        Msg::user(format!(
            "Notes about a person:\n{list}\n\n{context}The person asks: \"{question}\"\n\n\
             asked_for: the exact piece of information they want.\n\
             note: the number of the one note that states it, in any wording, or 0 if none does.\n\
             note_states_it: true only if that note really contains the information. A note about a cat does not answer a question about a dog. A note that someone has a sister does not give her age.\n\
             answer: the information, using the note's own words. If they ask about the past or how something used to be, use the note's \"before\" part. Empty if no note states it."
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.0, max_tokens: 160, schema: Some(schema) })?;
    let n = v["note"].as_u64().unwrap_or(0) as usize;
    let answer = v["answer"].as_str().unwrap_or("").trim().to_string();
    if v["note_states_it"] != true || n == 0 || n > notes.len() || answer.is_empty() {
        return Ok(Knowing::No);
    }
    let said = stems(&answer);
    let there = stems(&line(&notes[n - 1], now));
    let asked = stems(question);
    let fresh: Vec<_> = said.iter().filter(|w| !asked.contains(*w)).collect();
    let grounded = fresh.iter().filter(|w| there.contains(**w)).count();
    if !fresh.is_empty() && grounded * 2 < fresh.len() {
        return Ok(Knowing::No);
    }
    Ok(Knowing::Yes(answer))
}

/// One memory, as she'd note it to herself.
pub fn line(m: &Remembered, now: i64) -> String {
    let mut s = m.text.trim_end_matches('.').to_string();
    if !m.before.is_empty() {
        let old: Vec<String> = m.before.iter().map(|(t, until)| format!("{} (until {})", t.trim_end_matches('.'), ago(*until, now))).collect();
        s.push_str(&format!(" [now]. Before: {}", old.join("; before that: ")));
    } else {
        s.push_str(&format!(" ({})", ago(m.at, now)));
    }
    s
}

pub fn ago(at: i64, now: i64) -> String {
    let d = (now - at).max(0);
    match d {
        0..3600 => "just now".into(),
        3600..64800 => "earlier today".into(),
        64800..172800 => "yesterday".into(),
        _ if d < 14 * 86400 => format!("{} days ago", d / 86400),
        _ if d < 70 * 86400 => format!("{} weeks ago", d / 604800),
        _ => format!("{} months ago", d / 2_629_800),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_and_slow_readings_combine() {
        assert_eq!(settle(Some(Kind::Crisis), Kind::Joke), Kind::Crisis);
        assert_eq!(settle(Some(Kind::AskMemory), Kind::Advice), Kind::Advice);
        assert_eq!(settle(Some(Kind::AskMemory), Kind::SmallTalk), Kind::AskMemory);
        assert_eq!(settle(None, Kind::Thanks), Kind::Thanks);
    }

    #[test]
    fn notes_go_on_the_last_message_only() {
        let h = [Msg::system("a"), Msg::user("b"), Msg::her("c"), Msg::user("d")];
        let n = with_notes(&h, "x");
        assert_eq!(&n[..3], &h[..3]);
        assert_eq!(n[3].text, "d\n\n[x]");
    }

    #[test]
    fn a_changed_fact_reads_with_its_past() {
        let m = Remembered {
            kind: crate::store::Kind::Fact, id: 1, at: 0, text: "Sam's cat is called Taro.".into(),
            before: vec![("Sam's cat is called Miso.".into(), 0)], score: 0.0, relevance: 0.0,
        };
        assert_eq!(line(&m, 3 * 86400), "Sam's cat is called Taro [now]. Before: Sam's cat is called Miso (until 3 days ago)");
    }
}
