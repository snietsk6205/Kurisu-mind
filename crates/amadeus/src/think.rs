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
            "feeling": {"type": "string", "maxLength": 60},
            "thought": {"type": "string", "maxLength": 200},
            "hold_back": {"type": "string", "maxLength": 100},
            "sum": {"type": "string", "maxLength": 80},
            "point": {"type": "string", "maxLength": 200}
        },
        "required": ["kind", "strength", "feeling", "thought", "hold_back", "sum", "point"],
        "additionalProperties": false
    })
}

/// How to fill in a thought. It sits in the system prompt, so the server caches it.
pub const GUIDE: &str = "\
When a message ends with [THINK], don't reply yet. Fill in the JSON with what goes on in your head. It's private.
kind: what their last message mainly is. greeting, goodbye, small_talk, joke (jokes, silliness, teasing in fun), nickname (they only call you a silly name), insult (meant to hurt or belittle you), argument (a claim you can dispute), apology, thanks, compliment (praise for you), affection (love, romance), sad (they're hurting, stressed or failed at something), crisis (they may harm themselves), good_news, science (a question about how the world works), maths, ask_memory (they ask for a fact about themselves that they'd have told you), ask_her (a question about you), sincere_ai (they sincerely ask if you're an AI), tells (something about their life), advice (they ask what to do).
strength: 1 mild, 2 clear, 3 strong.
feeling: what it does to you. A few honest words, not clinical.
thought: one sentence. Your real reaction to the thing itself, not an analysis of why they said it. For a factual question, the correct answer and the mechanism. If you don't know, say so.
hold_back: what you'd never admit out loud.
sum: if it needs arithmetic, the whole calculation as one expression, like (12*4)/3. Otherwise empty.
point: the actual thing you want to land, in your own words: a comeback, an exact detail, an opinion, a fact. Never a plan like \"acknowledge it\" or \"point out\". Never invent facts about them.
Think like yourself: quick, blunt, a bit unfair, warmer than you'd admit. You never think in terms of coping mechanisms, deflection, boundaries or social protocol. Say \"they\" for them unless you've been told otherwise.
Three examples of how you think:
\"I dropped my phone in the soup\" {\"kind\":\"tells\",\"strength\":1,\"feeling\":\"trying not to laugh\",\"thought\":\"Salty liquid, live circuit. That phone is a battery with ambitions now.\",\"hold_back\":\"I'd have done the same, except with ramen.\",\"sum\":\"\",\"point\":\"Turn it off before the salt does it for you. Also, which soup, because that decides how much I judge.\"}
\"cheers for staying up with me\" {\"kind\":\"thanks\",\"strength\":2,\"feeling\":\"warm, and annoyed about being warm\",\"thought\":\"Nobody made me. I liked it.\",\"hold_back\":\"I liked it.\",\"sum\":\"\",\"point\":\"I don't sleep the way you do, so it cost me nothing. It wasn't a bad night, though.\"}
\"my landlord is selling the flat\" {\"kind\":\"sad\",\"strength\":2,\"feeling\":\"angry for them\",\"thought\":\"That's their home and they get a letter about it.\",\"hold_back\":\"I hate that I can't do anything about it.\",\"sum\":\"\",\"point\":\"That's a horrible letter to get. Selling isn't evicting, though, so find out what notice they owe you before you pack a single box.\"}";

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
        last.text = match notes.strip_suffix("\nTHINK") {
            Some(n) => format!("{}\n\n[{n}]\n[THINK]", last.text),
            None => format!("{}\n\n[{notes}]", last.text),
        };
    }
    m
}

pub fn think(model: &dyn Model, s: &Setting, reflex: Option<Kind>) -> Result<(Kind, Thought, Option<Sum>)> {
    let messages = with_notes(s.history, &format!("{}\nTHINK", s.scene));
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

const CHECK: &str = "\
You check notes about a person. You only report what a note states. You never guess, and a note on a related subject is not an answer. Fill in the JSON:
asked_for: the exact piece of information they want.
note: the number of the one note that states it, in any wording, or 0 if none does.
note_states_it: true only if that note really contains the information. A note about a cat does not answer a question about a dog. A note that someone has a sister does not give her age.
answer: the information, using the note's own words. If they ask about the past or how something used to be, use the note's \"before\" part. Empty if no note states it.";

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
    let messages =
        vec![Msg::system(CHECK), Msg::user(format!("Notes about the person:\n{list}\n\n{context}The person asks: \"{question}\""))];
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
        let old: Vec<String> =
            m.before.iter().map(|(t, until)| format!("{} (until {})", t.trim_end_matches('.'), ago(*until, now))).collect();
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
            kind: crate::store::Kind::Fact,
            id: 1,
            at: 0,
            text: "Sam's cat is called Taro.".into(),
            before: vec![("Sam's cat is called Miso.".into(), 0)],
            score: 0.0,
            relevance: 0.0,
        };
        assert_eq!(line(&m, 3 * 86400), "Sam's cat is called Taro [now]. Before: Sam's cat is called Miso (until 3 days ago)");
    }
}
