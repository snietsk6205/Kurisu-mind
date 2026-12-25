//! What goes on before she answers: what is this, what does it do to me, what do I
//! remember, what do I think, what do I hold back. Then, if they asked about something
//! they told her, a separate check of whether she really knows it. Familiarity isn't
//! knowledge, for people or for models.

use crate::appraise::Kind;
use crate::calc::{self, Sum};
use crate::embed::{cosine, embed};
use crate::llm::{Ask, Model, Msg, ask_json};
use crate::recall::{Remembered, stems};
use crate::voice;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::LazyLock;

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
    /// What she typed and deleted.
    pub drafts: Vec<String>,
    pub sum: Option<String>,
    /// None: they didn't ask about something she'd have been told.
    pub knows: Option<bool>,
    pub answer: Option<String>,
}

/// How to think and how to speak. It sits in the system prompt, so the server caches it.
pub const GUIDE: &str = "\
Each message ends with a signal.
[SPEAK] means: write only the text message you send back. Anything in square brackets is yours alone, they can't see it.
[DRAFT] means: nothing is sent yet, you're trying replies out.
[THINK] means: don't reply yet. Write what goes on in your head, in these five lines:
kind: what their message mainly is, and 1 to 3 for how strong. One of: greeting, goodbye, small_talk, joke (jokes, silliness, teasing in fun), nickname (they only call you a silly name), insult (meant to hurt or belittle you), argument (a claim you can dispute), apology, thanks, compliment (praise for you), affection (love, romance), sad (they're hurting, stressed or failed at something), crisis (they may harm themselves), good_news, science (a question about how the world works), maths, ask_memory (they ask for a fact about themselves that they'd have told you), ask_her (a question about you), sincere_ai (they sincerely ask if you're an AI), tells (something about their life), advice (they ask what to do).
feeling: what it does to you.
thought: what you'd mutter under your breath. About the thing itself, never about why they said it. For a real question, the correct answer and the reason.
won't say: what you'd never admit.
sum: any arithmetic it needs, as one expression. Otherwise nothing.";

struct Sample {
    them: &'static str,
    text: String,
    vec: Vec<f32>,
}

/// How many samples open every chat. The rest only come to mind when they fit.
const OPENING: usize = 11;
/// How many old thoughts come to mind for each message.
const ECHOES: usize = 3;

/// Thoughts she has had, from assets/thoughts.txt.
fn bank() -> &'static [Sample] {
    static BANK: LazyLock<Vec<Sample>> = LazyLock::new(|| {
        let lines = include_str!("../assets/thoughts.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
        lines
            .map(|l| {
                let f: Vec<_> = l.split('|').map(str::trim).collect();
                let [them, kind, feeling, thought, hold, sum] = f[..] else { panic!("thoughts.txt needs six fields: {l}") };
                let text =
                    format!("kind: {kind}\nfeeling: {feeling}\nthought: {thought}\nwon't say: {hold}\nsum: {sum}").trim_end().to_string();
                Sample { them, text, vec: embed(them) }
            })
            .collect()
    });
    &BANK
}

pub fn samples() -> Vec<(&'static str, String)> {
    bank().iter().take(OPENING).map(|s| (s.them, s.text.clone())).collect()
}

/// The thoughts she had when something like this came up before.
fn echoes(heard: &str, n: usize) -> String {
    let v = embed(heard);
    let mut near: Vec<_> = bank().iter().skip(OPENING).map(|s| (cosine(&v, &s.vec), s)).collect();
    near.sort_by(|a, b| b.0.total_cmp(&a.0));
    near.iter().take(n).map(|(_, s)| format!("\"{}\"\n{}", s.them, s.text)).collect::<Vec<_>>().join("\n\n")
}

pub struct Setting<'a> {
    /// System prompt and chat so far, ending with their new message.
    pub history: &'a [Msg],
    pub heard: &'a str,
    pub scene: &'a str,
}

/// Attach private notes to the last message, and say whether to think or to speak. The
/// shared prefix stays identical between the two, so the server can reuse its work.
pub fn with_notes(history: &[Msg], notes: &str, signal: &str) -> Vec<Msg> {
    let mut m = history.to_vec();
    if let Some(last) = m.last_mut() {
        last.text = format!("{}\n\n[{notes}]\n[{signal}]", last.text);
    }
    m
}

pub fn think(model: &dyn Model, s: &Setting, reflex: Option<Kind>) -> Result<(Kind, Thought, Option<Sum>)> {
    let mut scene = format!("Thoughts you've had about other messages:\n{}\n\n{}", echoes(s.heard, ECHOES), s.scene);
    let mut raw = String::new();
    let mut kind = Kind::SmallTalk;
    for attempt in 0..3 {
        let messages = with_notes(s.history, &format!("{scene}\nDon't reply yet. Five lines, starting with kind:"), "THINK");
        raw.clear();
        model.chat(&Ask { messages, temperature: 0.8, max_tokens: 170, schema: None }, &mut |t| {
            raw.push_str(t);
            let so_far = raw.trim_start();
            // She started answering instead of thinking. Stop at the first word.
            let thinking = "kind:".starts_with(so_far) || so_far.starts_with("kind:");
            thinking && so_far.matches('\n').count() < 5
        })?;
        if std::env::var_os("AMADEUS_TRACE").is_some() {
            eprintln!("--- thinking\n{raw}");
        }
        kind = settle(reflex, Kind::parse(level(&raw).0.trim_end_matches(',')).unwrap_or(Kind::SmallTalk));
        let thought = part(&raw, "thought");
        let done = !thought.is_empty();
        let borrowed = bank().iter().any(|b| voice::shares_run(&thought, &b.text, 6));
        // Diagnosing someone isn't thinking about what they said, and neither is repeating
        // an old thought. Think again, once.
        let good = !borrowed && voice::usable_thought(&thought, kind);
        if done && (attempt > 0 || good || matches!(kind, Kind::Maths | Kind::AskMemory | Kind::Crisis)) {
            if borrowed {
                raw = raw.replace("thought:", "borrowed:");
            }
            break;
        }
        if borrowed {
            scene.push_str("\nThat was an old thought. Have a new one, about exactly what they just said.");
            continue;
        }
        if done {
            scene.push_str("\nNo lab words and no diagnosing them. Think like a sharp friend hearing this across a table.");
        }
    }
    let str = |k: &str| part(&raw, k);
    // Her own arithmetic never counts. Rust works it out, from the question itself if it
    // can, and otherwise from an expression that two separate readings agree on.
    let sums = matches!(kind, Kind::Maths | Kind::Science | Kind::Advice | Kind::Argument | Kind::Joke | Kind::Tells);
    let mut sum = calc::settle(s.heard).filter(|_| sums);
    if sum.is_none() && sums && calc::digits(s.heard).chars().any(|c| c.is_ascii_digit()) {
        let guess = calc::eval(&str("sum")).filter(|_| str("sum").chars().any(|c| c.is_ascii_digit())).map(|v| Sum::new(str("sum"), v));
        if kind == Kind::Maths {
            sum = work_out(model, s.heard, guess)?;
        }
    }
    let t = Thought {
        kind: kind.key(),
        strength: level(&raw).1,
        feeling: str("feeling"),
        thought: str("thought"),
        hold_back: str("won't say"),
        sum: sum.as_ref().map(|s| format!("{} = {}", s.expr, s.answer)),
        ..Thought::default()
    };
    Ok((kind, t, sum))
}

const WORKING: &str = "\
You turn a word problem into one arithmetic expression. Think through it in a few short lines: what is asked, what is given, what must be added, subtracted, multiplied or divided. Don't calculate anything yourself. The last line is `expression:` and then only numbers, + - * / ^ ( ) and sqrt. Percentages become decimals. The expression must give exactly the number asked for, in the unit asked for.";

/// Set the problem up again from nothing, and believe the answer two readings share.
fn work_out(model: &dyn Model, question: &str, first: Option<Sum>) -> Result<Option<Sum>> {
    let mut seen: Vec<Sum> = first.into_iter().collect();
    for temperature in [0.0, 0.5, 0.8] {
        let messages = vec![Msg::system(WORKING), Msg::user(question)];
        let raw = model.chat(&Ask { messages, temperature, max_tokens: 260, schema: None }, &mut |_| true)?;
        let expr = raw
            .lines()
            .rev()
            .find_map(|l| l.to_lowercase().split_once("expression:").map(|(_, e)| e.trim().trim_matches(['`', '*', ' ']).to_string()));
        if let Some(sum) = expr.and_then(|e| calc::eval(&e).map(|v| Sum::new(e, v))) {
            if let Some(same) = seen.iter().find(|s| (s.values[0] - sum.values[0]).abs() < 1e-6 * sum.values[0].abs().max(1.0)) {
                return Ok(Some(same.clone()));
            }
            seen.push(sum);
        }
    }
    // No two agree, so there is no answer to vouch for.
    Ok(None)
}

/// "sad 2" as its two parts.
fn level(raw: &str) -> (String, u8) {
    let k = part(raw, "kind");
    match k.rsplit_once(' ') {
        Some((word, n)) => (word.trim().to_string(), n.parse().unwrap_or(1)),
        None => (k, 1),
    }
}

/// One labelled line of a thought.
fn part(raw: &str, key: &str) -> String {
    raw.replace('’', "'")
        .lines()
        .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix(':').map(|v| v.trim().trim_matches('"').to_string()))
        .unwrap_or_default()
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
    fn her_old_thoughts_pass_her_own_check() {
        assert!(bank().len() > 60);
        for b in bank() {
            let kind = Kind::parse(&level(&b.text).0).expect(b.them);
            assert!(voice::usable_thought(&part(&b.text, "thought"), kind), "{}", b.text);
        }
        assert!(echoes("I failed my driving test", 1).contains("the word that stings"));
    }

    #[test]
    fn fast_and_slow_readings_combine() {
        assert_eq!(settle(Some(Kind::Crisis), Kind::Joke), Kind::Crisis);
        assert_eq!(settle(Some(Kind::AskMemory), Kind::Advice), Kind::Advice);
        assert_eq!(settle(Some(Kind::AskMemory), Kind::SmallTalk), Kind::AskMemory);
        assert_eq!(settle(None, Kind::Thanks), Kind::Thanks);
    }

    #[test]
    fn thoughts_are_read_line_by_line() {
        for (_, t) in samples() {
            assert!(Kind::parse(part(&t, "kind").split(' ').next().unwrap()).is_some(), "{t}");
            assert!(!part(&t, "feeling").is_empty() && !part(&t, "thought").is_empty() && !part(&t, "won't say").is_empty());
        }
        assert_eq!(part("kind: joke 1\nwon’t say: ha", "won't say"), "ha");
        assert_eq!(part("nonsense", "kind"), "");
    }

    #[test]
    fn notes_go_on_the_last_message_only() {
        let h = [Msg::system("a"), Msg::user("b"), Msg::her("c"), Msg::user("d")];
        let n = with_notes(&h, "x", "SPEAK");
        assert_eq!(&n[..3], &h[..3]);
        assert_eq!(n[3].text, "d\n\n[x]\n[SPEAK]");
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
