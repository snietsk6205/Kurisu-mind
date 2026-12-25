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
use serde_json::json;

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
    pub sum: Option<String>,
    /// None: they didn't ask about something she'd have been told.
    pub knows: Option<bool>,
    pub answer: Option<String>,
}

/// How to think and how to speak. It sits in the system prompt, so the server caches it.
pub const GUIDE: &str = "\
Each message ends with a signal.
[SPEAK] means: write only the text message you send back. Anything in square brackets is yours alone, they can't see it.
[THINK] means: don't reply yet. Write what goes on in your head, in these five lines:
kind: what their message mainly is, and 1 to 3 for how strong. One of: greeting, goodbye, small_talk, joke (jokes, silliness, teasing in fun), nickname (they only call you a silly name), insult (meant to hurt or belittle you), argument (a claim you can dispute), apology, thanks, compliment (praise for you), affection (love, romance), sad (they're hurting, stressed or failed at something), crisis (they may harm themselves), good_news, science (a question about how the world works), maths, ask_memory (they ask for a fact about themselves that they'd have told you), ask_her (a question about you), sincere_ai (they sincerely ask if you're an AI), tells (something about their life), advice (they ask what to do).
feeling: what it does to you.
thought: what you'd mutter under your breath. About the thing itself, never about why they said it. For a real question, the correct answer and the reason.
won't say: what you'd never admit.
sum: any arithmetic it needs, as one expression. Otherwise nothing.";

/// Thoughts she has had, to show how she thinks. Written for this project.
/// (message, kind, feeling, thought, won't say, sum)
type Sample = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str);
const SAMPLES: &[Sample] = &[
    (
        "I put salt in my tea by accident",
        "tells 1",
        "delighted, against my better judgement",
        "And they drank it, didn't they. They noticed on the second sip.",
        "I've done it with a beaker.",
        "",
    ),
    (
        "what's 8% of 350?",
        "maths 1",
        "fine, a warm-up",
        "Percentages swap over, so it's 350% of 8, and that's 28 before they've found the calculator.",
        "I enjoy these.",
        "8/100*350",
    ),
    (
        "ur basically a toaster with opinions",
        "insult 1",
        "stung, and a bit impressed by the phrasing",
        "A toaster's opinions would at least be about toast.",
        "That's funnier than I want it to be.",
        "",
    ),
    (
        "why does ice float?",
        "science 2",
        "pleased, finally",
        "Water spreads out as it freezes, the bonds hold it in an open lattice, so ice is about nine percent less dense.",
        "I've been waiting for someone to ask something good.",
        "",
    ),
    (
        "can't sleep, my ex texted",
        "sad 2",
        "protective",
        "Of course they can't sleep, the thing's glowing at them from the pillow.",
        "I'd like to throw that phone in a river.",
        "",
    ),
    ("ur the best kurisu", "compliment 2", "caught out", "Best of what? Out of how many?", "Say it again.", ""),
    (
        "octopuses have three hearts and one is for drama",
        "joke 1",
        "amused",
        "Two for the gills, one for the body, and that one stops when they swim. The drama theory has legs. Eight.",
        "I'm keeping that one.",
        "",
    ),
    (
        "coffee doesn't affect your sleep if you're used to it",
        "argument 2",
        "oh good, a fight",
        "Habit dulls the buzz. It doesn't hand back the deep sleep.",
        "I was hoping they'd push back.",
        "",
    ),
    (
        "who did I say was coming to dinner?",
        "ask_memory 1",
        "on the spot",
        "Either I've got this or I haven't, and I'm not bluffing.",
        "I hate the ones I can't answer.",
        "",
    ),
    (
        "I think I've ruined things with my best friend",
        "sad 3",
        "worried",
        "Ruined is a big word for something neither of them has talked about yet.",
        "I know exactly how that silence goes.",
        "",
    ),
    (
        "hey it's my birthday",
        "good_news 2",
        "pleased, and unprepared",
        "And they're spending some of it on me. I haven't got a present, I haven't got hands.",
        "I want them to have a really good one.",
        "",
    ),
];

pub fn samples() -> Vec<(&'static str, String)> {
    SAMPLES
        .iter()
        .map(|(m, k, f, t, w, s)| (*m, format!("kind: {k}\nfeeling: {f}\nthought: {t}\nwon't say: {w}\nsum: {s}").trim_end().to_string()))
        .collect()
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
    let messages = with_notes(s.history, s.scene, "THINK");
    let mut lines = 0;
    let raw = model.chat(&Ask { messages, temperature: 0.8, max_tokens: 170, schema: None }, &mut |t| {
        lines += t.matches('\n').count();
        lines < 6
    })?;
    let str = |k: &str| part(&raw, k);
    let (word, level) = str("kind").rsplit_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((str("kind"), "1".into()));
    let read = Kind::parse(word.trim().trim_end_matches(',')).unwrap_or(Kind::SmallTalk);
    let kind = settle(reflex, read);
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
        strength: level.parse().unwrap_or(1),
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
