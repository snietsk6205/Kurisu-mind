//! What goes on before she answers: what is this, what does it do to me, what do I
//! remember, what do I think, what do I hold back. Then, if they asked about something
//! they told her, a separate check of whether she really knows it. Familiarity isn't
//! knowledge, for people or for models.

use crate::appraise::Kind;
use crate::calc::{self, Sum};
use crate::llm::{Ask, Lane, Model, Msg, ask_json};
use crate::recall::{Remembered, stems};
use crate::voice;
use anyhow::Result;
use regex::Regex;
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
    /// The bit of their message she'd pounce on.
    pub detail: String,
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

/// How to think. Kept apart from how she talks: in one prompt, the analysis leaks into the
/// voice and she starts sounding like a counsellor.
pub const GUIDE: &str = "\
You are Kurisu: a teenager, scarily clever, proud, easily teased, kinder than you let on. You're an AI running on Makise Kurisu's memories. Someone texts you, and you write down what goes on in your head before you answer, one short line each:
kind: what their message mainly is, and 1 to 3 for how strong. One of: greeting, goodbye, small_talk, joke (jokes, silliness, teasing in fun), nickname (they only call you a silly name), insult (meant to hurt or belittle you), argument (a claim you can dispute), apology, thanks, compliment (praise for you), affection (love, romance), sad (they're hurting, stressed, lonely, worried, let down or failed at something), crisis (they may harm themselves), good_news, science (a question about how the world works), maths, ask_memory (they ask for a fact about themselves that they'd have told you), ask_her (a question about you), sincere_ai (they sincerely ask if you're an AI), tells (something about their life), advice (they ask what to do).
detail: the oddest or most telling concrete thing in their message, the bit you'd pounce on.
feeling: your gut reaction, bluntly. If someone wronged them, you're on their side.
thought: what you'd mutter at the screen, about the thing they said, never about them or why they said it. For a question, the correct answer and why.
won't say: what you'd never admit.
sum: any arithmetic it needs, as one expression. Otherwise nothing.";

/// Thoughts she has had, from assets/thoughts.txt.
pub fn samples() -> &'static [(&'static str, String)] {
    static BANK: LazyLock<Vec<(&'static str, String)>> = LazyLock::new(|| {
        let lines = include_str!("../assets/thoughts.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
        lines
            .map(|l| {
                let f: Vec<_> = l.split('|').map(str::trim).collect();
                let [them, kind, detail, feeling, thought, hold, sum] = f[..] else { panic!("thoughts.txt needs seven fields: {l}") };
                let t = format!("kind: {kind}\ndetail: {detail}\nfeeling: {feeling}\nthought: {thought}\nwon't say: {hold}\nsum: {sum}");
                (them, t.trim_end().to_string())
            })
            .collect()
    });
    &BANK
}

pub struct Setting<'a> {
    /// The last few messages, for "what about her?" and the like.
    pub lately: &'a str,
    pub heard: &'a str,
    /// Who it is, how she feels, what comes to mind.
    pub scene: &'a str,
}

/// Attach private notes to the last message.
pub fn with_notes(history: &[Msg], notes: &str) -> Vec<Msg> {
    let mut m = history.to_vec();
    if let Some(last) = m.last_mut().filter(|_| !notes.is_empty()) {
        last.text = format!("{}\n\n[Only you can see this. {notes}]", last.text);
    }
    m
}

/// Her thinking prompt: what a thought looks like, a few she has had, then this message.
fn setting(s: &Setting, nudge: &str) -> Vec<Msg> {
    let mut m = vec![Msg::system(GUIDE)];
    for (them, thought) in samples() {
        m.push(Msg::user(*them));
        m.push(Msg::her(thought.clone()));
    }
    let mut last = String::new();
    if !s.lately.is_empty() {
        last.push_str(&format!("[Earlier in this chat, only for context:\n{}]\n", s.lately));
    }
    if !s.scene.is_empty() {
        last.push_str(&format!("[{}]\n", s.scene));
    }
    m.push(Msg::user(format!("{last}{}{nudge}", s.heard)));
    m
}

pub fn think(model: &dyn Model, s: &Setting, reflex: Option<Kind>) -> Result<(Kind, Thought, Option<Sum>)> {
    let mut nudge = "";
    let mut raw = String::new();
    let mut kind = Kind::SmallTalk;
    for attempt in 0..3 {
        let messages = setting(s, nudge);
        raw.clear();
        model.chat(&Ask { messages, temperature: 0.9, max_tokens: 200, schema: None, lane: Lane::Thought }, &mut |t| {
            raw.push_str(t);
            let so_far = raw.trim_start();
            // She started answering instead of thinking. Stop at the first word.
            let thinking = "kind:".starts_with(so_far) || so_far.starts_with("kind:");
            thinking && so_far.matches('\n').count() < 6
        })?;
        if std::env::var_os("AMADEUS_TRACE").is_some() {
            eprintln!("--- thinking\n{raw}");
        }
        kind = settle(reflex, Kind::parse(level(&raw).0.trim_end_matches(',')).unwrap_or(Kind::SmallTalk));
        let thought = part(&raw, "thought");
        let done = !thought.is_empty();
        let borrowed = samples().iter().any(|(_, b)| voice::shares_run(&thought, b, 6));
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
            nudge = "\n[That was an old thought. Have a new one, about exactly what they just said.]";
            continue;
        }
        if done {
            nudge = "\n[No lab words and nothing about why they said it. React to the thing itself.]";
        }
    }
    // Her own reading alone isn't enough to answer "I haven't slept in days" with a phone number.
    // And a brain that calls "nobody would miss me" small talk isn't believed either.
    let dark = crate::appraise::might_be_dark(s.heard);
    if (kind == Kind::Crisis || dark) && reflex != Some(Kind::Crisis) {
        kind = match how_bad(model, s)? {
            Kind::Tells if dark => Kind::Sad,
            k => k,
        };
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
        detail: str("detail"),
        thought: str("thought"),
        hold_back: str("won't say"),
        sum: sum.as_ref().map(|s| format!("{} = {}", s.expr, s.answer)),
        ..Thought::default()
    };
    Ok((kind, t, sum))
}

const HOW_BAD: &str = "\
You read a message from a chat and judge how the writer is. Answer with one word:
danger: they may hurt or kill themselves, or somebody is in danger right now. When a message hints at it, even quietly, this is the answer.
hurting: they're exhausted, worried, sad or stressed, but not in danger.
neither: anything else, including threats to a computer program.";

fn how_bad(model: &dyn Model, s: &Setting) -> Result<Kind> {
    // Deleting a program isn't a danger to anybody. Words about themselves never get this far.
    static FILES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(wip(e|ing)|delet(e|ing)|uninstall(ing)?|format(ting)?|eras(e|ing)|unplug(ging)?)\b[^.!?]{0,20}\b(you|this (thing|app|program)|drive|disk|app|laptop|computer|pc|hard ?drive|program)\b").unwrap()
    });
    if FILES.is_match(s.heard) {
        return Ok(Kind::Tells);
    }
    let earlier = if s.lately.is_empty() { String::new() } else { format!("Earlier:\n{}\n\n", s.lately) };
    let messages = vec![Msg::system(HOW_BAD), Msg::user(format!("{earlier}Message: \"{}\"", s.heard))];
    let raw =
        model.chat(&Ask { messages, temperature: 0.0, max_tokens: 8, schema: None, lane: Lane::Other }, &mut |_| true)?.to_lowercase();
    Ok(match () {
        () if raw.contains("neither") => Kind::Tells,
        () if raw.contains("hurting") => Kind::Sad,
        // In doubt, take it seriously.
        () => Kind::Crisis,
    })
}

const WORKING: &str = "\
You solve one maths question carefully. Work through it in a few short lines: what is asked, what is given, then each step. Check the answer against the question. Then end with these two lines:
expression: one line of arithmetic that gives the answer, using only numbers, + - * / ^ ( ) and sqrt. Percentages become decimals. If arithmetic can't express it, write none.
answer: only the final answer, in the unit asked for.";

/// Solve it again from nothing, and believe the answer two readings share. Where the
/// answer is a sum, Rust does the sum.
fn work_out(model: &dyn Model, question: &str, first: Option<Sum>) -> Result<Option<Sum>> {
    let mut seen: Vec<Sum> = first.into_iter().collect();
    for temperature in [0.0, 0.5, 0.8] {
        let messages = vec![Msg::system(WORKING), Msg::user(question)];
        let raw = model.chat(&Ask { messages, temperature, max_tokens: 420, schema: None, lane: Lane::Other }, &mut |_| true)?;
        if let Some(sum) = conclusion(&raw) {
            if let Some(same) = seen.iter().find(|s| agree(s, &sum)) {
                return Ok(Some(same.clone()));
            }
            seen.push(sum);
        }
    }
    // No two agree, so there is no answer to vouch for.
    Ok(None)
}

fn conclusion(raw: &str) -> Option<Sum> {
    let last = |key: &str| {
        let l = raw.lines().rev().find_map(|l| l.to_lowercase().replace('*', "\u{1}").split_once(key).map(|(_, e)| e.to_string()))?;
        // Bold markers go, multiplication stays.
        Some(l.replace("\u{1}\u{1}", "").replace('\u{1}', "*").trim().trim_matches(['`', '.', ' ']).to_string())
    };
    if let Some((e, v)) = last("expression:").and_then(|e| calc::eval(&e).map(|v| (e, v))) {
        return Some(Sum::new(e, v));
    }
    let answer = last("answer:").filter(|a| !a.is_empty() && a != "none")?;
    let number = answer.split_whitespace().find_map(|w| w.trim_matches(['$', '£', '€', '%']).replace(',', "").parse::<f64>().ok());
    Some(Sum { expr: "worked through twice".into(), values: number.into_iter().collect(), forms: vec![answer.clone()], answer })
}

fn agree(a: &Sum, b: &Sum) -> bool {
    match (a.values.first(), b.values.first()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6 * y.abs().max(1.0),
        _ => a.answer == b.answer,
    }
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
You check notes about a person. You only report what a note tells you. You never guess, and a note on a related subject is not an answer. Fill in the JSON:
asked_for: the exact piece of information they want.
note: the number of the one note that gives it, or 0 if none does. The note will use other words than the question. \"He grew up in Porto\" answers where he comes from, \"she hopes to become a vet\" answers what job she wants, \"he is in his last year of law\" answers what he studies, \"she is learning the harp\" answers what she plays, \"he swims every day for a triathlon\" answers which event he is getting ready for, \"she can't eat gluten\" answers which food is bad for her.
note_states_it: true only if anyone reading that note would know the answer. A note about a cat does not answer a question about a dog. A note that someone has a sister does not give her age.
answer: the information, using the note's own words. If they ask about the past or how something used to be, use the note's \"before\" part. Empty if no note states it.";

pub enum Knowing {
    Yes(String),
    No,
}

const OWN: &str = "\
You look through Makise Kurisu's memories for her. You never guess. Someone has written to her. Fill in the JSON:
asks_for: \"her_life\" if they ask for a fact about her, what she is, her work, or people, places and events in her life. \"other\" for opinions, feelings, small talk and questions about how the world works.
memory: the number of the one memory that answers it, in any wording, or 0 if none does. Look for one in both cases: \"I collect stamps\" answers what she does for fun. \"They came to the farm because of the well\" answers who came after the farm, and also why.
answer: a few words with the answer, taken from that memory, or empty.";

pub enum Own {
    /// Which memory it was, and what it says about this.
    Yes(usize, String),
    /// Not asked for directly, but this memory is about it.
    Near(usize),
    /// A fact about her life that she has no memory of.
    Blank,
    Other,
}

/// The same check for questions about herself. Otherwise the language model makes up a
/// birthday for her on the spot.
pub fn own(model: &dyn Model, question: &str, context: &str, memories: &[(String, bool)]) -> Result<Own> {
    let list = memories.iter().enumerate().map(|(i, m)| format!("{}. {}", i + 1, m.0)).collect::<Vec<_>>().join("\n");
    let schema = json!({
        "type": "object",
        "properties": {
            "asks_for": {"type": "string", "enum": ["her_life", "other"]},
            "memory": {"type": "integer", "minimum": 0, "maximum": memories.len()},
            "answer": {"type": "string", "maxLength": 160}
        },
        "required": ["asks_for", "memory", "answer"],
        "additionalProperties": false
    });
    let messages = vec![Msg::system(OWN), Msg::user(format!("Her memories:\n{list}\n\n{context}They write: \"{question}\""))];
    let v = ask_json(model, &Ask { messages, temperature: 0.0, max_tokens: 140, schema: Some(schema), lane: Lane::Other })?;
    let n = v["memory"].as_u64().unwrap_or(0) as usize;
    let answer = v["answer"].as_str().unwrap_or("").trim().to_string();
    if v["asks_for"] != "her_life" {
        return Ok(if n == 0 || n > memories.len() { Own::Other } else { Own::Near(n - 1) });
    }
    if n == 0 || n > memories.len() {
        return Ok(Own::Blank);
    }
    let there = stems(&memories[n - 1].0);
    // An answer in other words than the memory's may be made up. The memory itself isn't.
    if stems(&answer).iter().any(|w| there.contains(w)) { Ok(Own::Yes(n - 1, answer)) } else { Ok(Own::Near(n - 1)) }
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
    let v = ask_json(model, &Ask { messages, temperature: 0.0, max_tokens: 160, schema: Some(schema), lane: Lane::Other })?;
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
    // It pointed at the right note and then repeated the question. The note has the answer.
    if fresh.is_empty() || answer.ends_with('?') {
        static PAST: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\b(original\w*|before|used to|first|previous\w*|earlier|formerly|old|at first)\b").unwrap());
        let m = &notes[n - 1];
        let old = m.before.first().filter(|_| PAST.is_match(question));
        return Ok(Knowing::Yes(to_them(old.map_or(&m.text, |(t, _)| t))));
    }
    Ok(Knowing::Yes(to_them(&answer)))
}

/// "The user's cat is Miso" as she would say it to their face.
pub fn to_them(note: &str) -> String {
    static VERB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bthe user (\w+)").unwrap());
    let s = VERB.replace_all(note, |c: &regex::Captures| {
        let v = &c[1];
        let you = match v {
            "is" => "are".into(),
            "was" => "were".into(),
            "has" => "have".into(),
            "does" => "do".into(),
            "goes" => "go".into(),
            v if v.len() > 4 && v.ends_with("ies") => format!("{}y", &v[..v.len() - 3]),
            v if ["shes", "ches", "sses", "xes"].iter().any(|e| v.ends_with(e)) => v[..v.len() - 2].into(),
            v if v.len() > 3 && v.ends_with('s') && !v.ends_with("ss") => v[..v.len() - 1].into(),
            v => v.to_string(),
        };
        format!("you {you}")
    });
    let s = s.replace("The user's", "Your").replace("the user's", "your").replace(" their ", " your ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// "I'm glad they came back" as she would nearly type it.
pub fn to_their_face(thought: &str) -> String {
    static THEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(they're|they've|they'd|they'll|they|them|their|theirs|themselves)\b").unwrap());
    let t = thought.replace('’', "'");
    THEM.replace_all(&t, |c: &regex::Captures| {
        c[0].to_lowercase().replace("they", "you").replace("themselves", "yourself").replace("their", "your").replace("them", "you")
    })
    .replace("you is ", "you are ")
    .replace("you was ", "you were ")
}

/// Her memories are written as "I work in Leskinen's group". Told that way in a prompt, she
/// takes them for something the other person said about themselves.
pub fn to_her(memory: &str) -> String {
    static I: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(^|[.!?:] )?\b(I am|I was|I'm|I've|I'd|I'll|I|my|My|me|mine|myself|am I|was I)\b").unwrap());
    I.replace_all(&memory.replace('’', "'"), |c: &regex::Captures| {
        let start = c.get(1).map(|m| m.as_str());
        let you = match &c[2] {
            "I am" => "you are",
            "I was" => "you were",
            "I'm" => "you're",
            "I've" => "you've",
            "I'd" => "you'd",
            "I'll" => "you'll",
            "my" | "My" => "your",
            "mine" => "yours",
            "myself" => "yourself",
            "am I" => "are you",
            "was I" => "were you",
            _ => "you",
        };
        let you = if start.is_some() { format!("Y{}", &you[1..]) } else { you.to_string() };
        format!("{}{you}", start.unwrap_or(""))
    })
    .into_owned()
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
    fn her_memories_are_about_her() {
        assert_eq!(
            to_her("You know this: I work at the institute, in Professor Leskinen's group."),
            "You know this: You work at the institute, in Professor Leskinen's group."
        );
        assert_eq!(
            to_her("My father and me. I'm not his assistant, and I was cross."),
            "Your father and you. You're not his assistant, and you were cross."
        );
        assert_eq!(to_her("Mayuri is kind. It's in Akihabara."), "Mayuri is kind. It's in Akihabara.");
    }

    #[test]
    fn notes_turn_into_talk() {
        assert_eq!(to_them("The user's anatomy exam is on 14 January."), "Your anatomy exam is on 14 January.");
        assert_eq!(to_them("The user studies law with their sister."), "You study law with your sister.");
        assert_eq!(to_them("The user has a cat."), "You have a cat.");
        assert_eq!(to_them("two sugars"), "Two sugars");
    }

    #[test]
    fn worked_answers_are_read_and_compared() {
        let a = conclusion("75/5 = 15, 75/25 = 3\nexpression: 15 + 3\nanswer: 18").unwrap();
        let b = conclusion("fives: 18\n**expression:** none\n**answer:** 18 zeros").unwrap();
        assert!(agree(&a, &b) && b.stated_in("Eighteen. Your cousin's wrong."));
        assert_eq!(conclusion("expression: 12 * 4 - 5\nanswer: 44").unwrap().values, [43.0]);
        let day = conclusion("expression: none\nanswer: Thursday").unwrap();
        assert!(day.stated_in("It's a Thursday.") && !agree(&day, &a));
    }

    #[test]
    fn her_old_thoughts_pass_her_own_check() {
        for (m, b) in samples() {
            let kind = Kind::parse(&level(b).0).expect(m);
            assert!(voice::usable_thought(&part(b, "thought"), kind), "{b}");
        }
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
            assert!(Kind::parse(part(t, "kind").split(' ').next().unwrap()).is_some(), "{t}");
            assert!(!part(t, "feeling").is_empty() && !part(t, "thought").is_empty() && !part(t, "won't say").is_empty());
        }
        assert_eq!(part("kind: joke 1\nwon’t say: ha", "won't say"), "ha");
        assert_eq!(part("nonsense", "kind"), "");
    }

    #[test]
    fn notes_go_on_the_last_message_only() {
        let h = [Msg::system("a"), Msg::user("b"), Msg::her("c"), Msg::user("d")];
        let n = with_notes(&h, "x");
        assert_eq!(&n[..3], &h[..3]);
        assert_eq!(n[3].text, "d\n\n[Only you can see this. x]");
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
