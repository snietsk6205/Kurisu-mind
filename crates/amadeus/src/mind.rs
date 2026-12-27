//! One turn of conversation, start to finish. The order matters: what they said is on
//! disk before she thinks about it, and her mood is on disk before she speaks.

use crate::appraise::{self, Kind};
use crate::digest::{self, Learned};
use crate::embed::embed;
use crate::llm::{Ask, Lane, Model, Msg};
use crate::mood::Mood;
use crate::persona::Line;
use crate::recall::{Query, Remembered, associate, recall};
use crate::store::{Kind as Mem, Message, SelfMemory, Store};
use crate::think::{self, Knowing, Own, Setting, Thought};
use crate::voice::{self, Duty};
use crate::{calc, critique, japanese, life, persona, sleep};
use anyhow::Result;
use chrono::{Local, TimeZone, Timelike};
use regex::Regex;
use std::sync::{Arc, LazyLock};

/// Memories that stay in mind from one message to the next.
const FOCUS: usize = 4;
/// Messages of the current chat she still hears word for word.
/// Old ones are dropped a block at a time: a window that slides every turn changes the
/// start of the prompt, and the server would have to read all of it again.
const VERBATIM: i64 = 8;
const BLOCK: i64 = 16;
const FACTS: usize = 10;
/// Notes read when they ask about themselves.
const CHECKED: usize = 30;
/// The same for her own life.
const OWN_CHECKED: usize = 20;
/// What her notes call someone who hasn't given a name yet.
const NOBODY: &str = "the user";
const EPISODES: usize = 3;
/// After this long, old messages aren't "this chat" any more.
const CHAT_GAP: i64 = 4 * 3600;

#[derive(Debug, Clone)]
pub enum Event {
    Stage(&'static str),
    Thought(Box<Thought>),
    Mood(Box<Mood>),
    /// A reply she typed and may not send.
    Draft(String),
    /// A sentence that passed the guard.
    Say(String),
    Done(String),
    /// She read it and didn't answer.
    Read,
    /// She has left the chat until this time.
    Left(i64),
}

/// Will she answer at all?
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stay {
    Answers,
    Ignores,
    /// She says one last thing and goes, for this many minutes.
    Leaves(i64),
}

/// Someone in trouble always gets an answer, and so does an apology. Otherwise she's free
/// to walk out on an insult, or to leave a "lol" from a stranger on read.
fn temper(kind: Kind, strength: u8, mood: &Mood, text: &str, away: bool, asked: bool, coin: bool) -> Stay {
    if matches!(kind, Kind::Crisis | Kind::Sad | Kind::Apology | Kind::SincereAi) {
        return Stay::Answers;
    }
    if away {
        return Stay::Ignores;
    }
    let words = text.split_whitespace().count();
    match kind {
        Kind::Insult if mood.irritation.max(mood.hurt) > 0.55 => Stay::Leaves(10 + 15 * i64::from(strength.min(3))),
        Kind::SmallTalk | Kind::Joke if words <= 2 && !text.contains('?') && !asked && mood.bond < 0.35 && coin => Stay::Ignores,
        _ => Stay::Answers,
    }
}

static FORUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)@ ?channel\b|\b(forums?|message boards?|image ?boards?|2ch\w*|4chan|5ch\w*|at ?channel|reddit|anonymous(ly)? (post|board|account)\w*|trolls?|threads?|lurk\w*|kuri ?gohan|netizen)\b").unwrap()
});
static DIARY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(your|a|the|private|secret) (private |secret )?(diary|journal)\b").unwrap());
static LATELY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(what'?s new|what (are|were|have) you (been )?(doing|working|reading|up to|thinking)|what did you do|how (was|is) your (day|week|work)|(your|any) (research|notebook|work|ideas?|news)|changed your mind)\b").unwrap()
});

pub struct Mind {
    pub store: Store,
    pub line: Line,
    model: Arc<dyn Model>,
    focus: Vec<(Mem, i64)>,
    clock_matters: bool,
    /// Added to the clock, so tests can live through weeks.
    skew: i64,
    /// Parts of her switched off by AMADEUS_WITHOUT, to find out whether they earn their place.
    without: String,
    /// Things about this start or the last moment that she'll notice once.
    pub noticed: Vec<String>,
    /// Replies since she last nearly said something she shouldn't.
    since_slip: u32,
    /// Drafts thrown away, and replies that needed the fallback line.
    pub redrafts: u32,
    pub fallbacks: u32,
}

/// Practice before the real chat: how she talks.
fn warm_up() -> Vec<Msg> {
    voice::warm_up().into_iter().flat_map(|(them, her)| [Msg::user(them), Msg::her(her)]).collect()
}

pub fn date(at: i64) -> String {
    Local.timestamp_opt(at, 0).single().map(|t| t.format("%A %-d %B %Y").to_string()).unwrap_or_default()
}

#[derive(Default)]
struct Draft {
    kept: Vec<String>,
    /// What was wrong with the sentences that were dropped.
    bad: Vec<String>,
    rejected: Vec<String>,
}

impl Draft {
    fn text(&self) -> String {
        self.kept.join(" ")
    }
}

/// The time. Tests move it, to let days pass.
pub fn clock() -> i64 {
    let skew = std::env::var("AMADEUS_CLOCK_SKEW").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    Local::now().timestamp() + skew
}

impl Mind {
    pub fn new(store: Store, line: Line, model: Arc<dyn Model>) -> Result<Self> {
        let skew = clock() - Local::now().timestamp();
        let m = Self {
            store,
            line,
            model,
            focus: vec![],
            clock_matters: true,
            skew,
            without: std::env::var("AMADEUS_WITHOUT").unwrap_or_default(),
            noticed: vec![],
            since_slip: 0,
            redrafts: 0,
            fallbacks: 0,
        };
        let mut m = m;
        persona::seed(&m.store, line, m.now())?;
        let now = m.now();
        life::seed(&mut m.store, line, now)?;
        Ok(m)
    }

    pub fn now(&self) -> i64 {
        Local::now().timestamp() + self.skew
    }

    fn lacks(&self, part: &str) -> bool {
        self.without.split_whitespace().any(|w| w == part)
    }

    pub fn who(&self) -> String {
        self.store.meta("name").ok().flatten().unwrap_or_else(|| NOBODY.into())
    }

    pub fn mood(&self) -> Result<Mood> {
        let mut m = self.store.mood()?;
        m.settle(self.now());
        Ok(m)
    }

    /// Between 8 and 24 messages, starting at the same place for 16 messages in a row.
    fn verbatim(&self) -> Result<Vec<Message>> {
        let mut v = self.store.recent((VERBATIM + BLOCK) as usize)?;
        let from = window_start(v.last().map_or(0, |m| m.id));
        v.retain(|m| m.id > from);
        Ok(v)
    }

    /// The conversation as the model sees it.
    fn history(&self) -> Result<(Vec<Msg>, Vec<String>)> {
        let mut h = vec![Msg::system(voice::who(self.line))];
        let mut recent = self.verbatim()?;
        if let Some(cut) = (1..recent.len()).rev().find(|i| recent[*i].at - recent[*i - 1].at > CHAT_GAP) {
            recent.drain(..cut);
        }
        // Templates need the first turn to be theirs, and turns to alternate.
        while recent.first().is_some_and(|m| m.hers) {
            recent.remove(0);
        }
        h.extend(warm_up());
        let start = h.len();
        for m in recent {
            let role = if m.hers { "assistant" } else { "user" };
            match h.last_mut() {
                Some(l) if l.role == role => l.text = format!("{}\n{}", l.text, m.text),
                _ => h.push(if m.hers { Msg::her(m.text) } else { Msg::user(m.text) }),
            }
        }
        if let Some(first) = h.get_mut(start) {
            first.text = format!("[Everything above was with other people, on other days. A new chat starts here.]\n{}", first.text);
        }
        let said = self.store.recent(24)?.into_iter().filter(|m| m.hers).map(|m| m.text).collect();
        Ok((h, said))
    }

    pub fn turn(&mut self, text: &str, on: &mut dyn FnMut(Event)) -> Result<String> {
        let now = self.now();
        let id = self.store.add_message(now, false, text)?;
        self.clock_matters = about_time(text);

        on(Event::Stage("remembering"));
        let vec = embed(text);
        let mut mood = self.mood()?;
        let mut memories = recall(&self.store, &Query { text, vec: &vec, mood: &mood, now }, FACTS, EPISODES)?;
        self.keep_in_focus(&mut memories)?;
        let (history, said) = self.history()?;
        let who = self.who();
        let before = history.iter().rev().filter(|m| m.role == "user").nth(1).filter(|_| history.len() > 2 + warm_up().len());
        let own = self.own_past()?;
        let mut scene = self.scene(&who, &memories, now);
        let mut lately_hers = self.on_her_mind(text)?;
        if !lately_hers.is_empty() {
            scene.push_str(&format!("\n{}", lately_hers.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n")));
        }

        // Who and what they mean has to come before the thought. She once thought "I have no
        // data on that individual" about her own professor, and then stood by it.
        let people = persona::known_by_name(&own, text);
        if !people.is_empty() {
            scene.push_str(&format!("\nYou know this: {}", think::to_her(&people.join(" "))));
        }

        on(Event::Stage("thinking"));
        let chat = &history[1 + warm_up().len()..];
        let lately: Vec<_> = chat[..chat.len().saturating_sub(1)]
            .iter()
            .rev()
            .take(4)
            .rev()
            .map(|m| format!("{}: {}", if m.role == "user" { "them" } else { "you" }, m.text))
            .collect();
        let lately = lately.join("\n");
        // "Show me your diary" isn't a question about them, whatever else it looks like.
        let secret = DIARY.is_match(text) || FORUM.is_match(text);
        let reflex = if secret { None } else { appraise::reflex(text) };
        let (mut kind, mut t, sum) = think::think(&*self.model, &Setting { lately: &lately, heard: text, scene: &scene }, reflex)?;
        t.remembered = memories.iter().filter(|m| m.relevance > 0.3).take(FOCUS).map(|m| think::line(m, now)).collect();

        if secret && matches!(kind, Kind::AskMemory | Kind::Maths) {
            kind = Kind::AskHer;
        }
        // "My birthday is the 3rd of October." It was taken for a question once, answered with
        // "you never told me that", and forgotten.
        if kind == Kind::AskMemory && !appraise::asks(text) {
            kind = Kind::Tells;
        }
        let grounds = memories
            .iter()
            .map(|m| think::line(m, now))
            .chain(history.iter().skip(1 + warm_up().len()).map(|m| m.text.clone()))
            .collect::<Vec<_>>();
        // Names from outside her world line that nobody has explained to her yet.
        let earlier = grounds[..grounds.len().saturating_sub(1)].join(" ");
        let mut own_word = String::new();
        let mut blank = false;
        let last = said.last().map(|r| format!("(Kurisu had just said: \"{r}\")\n")).unwrap_or_default();
        // The model reads "Who is Mayuri?" as a question about them. It isn't, unless they're in it.
        let in_it = !secret && appraise::first_person(text) && appraise::asks(text);
        let mut about_them = in_it && (kind == Kind::AskMemory || reflex == Some(Kind::AskMemory));
        // "What food could put me in hospital?" doesn't look like a question about their life.
        // Whether it is depends on whether her notes have the answer.
        if in_it && !about_them && matches!(kind, Kind::AskHer | Kind::SmallTalk | Kind::Tells | Kind::Science) {
            let q = Query { text, vec: &vec, mood: &mood, now };
            about_them = matches!(think::check(&*self.model, text, &last, &recall(&self.store, &q, 6, 2)?, now)?, Knowing::Yes(_));
        }
        if let Some(name) = persona::unheard(self.line, text, &earlier) {
            own_word = persona::blank_look(&name);
            blank = text.contains('?') && !name.eq_ignore_ascii_case("christina");
        } else if !in_it && text.contains('?') && persona::after_her_time(self.line, text) && !appraise::wants_an_opinion(text) {
            own_word = "They ask about something after your memories end. You can't know what happened then, to anybody, and nobody has told you. Say plainly that you don't know, and don't act as if you were keeping it from them.".into();
            if !people.is_empty() {
                // Told only that she can't know, she said she had no idea who Okabe is.
                own_word = format!("You do know this, from before: {} {own_word}", people.join(" "));
            }
            blank = true;
        } else if !secret
            && !about_them
            && (text.contains('?') || persona::names_someone(text))
            && !matches!(kind, Kind::Sad | Kind::Crisis | Kind::Maths | Kind::Advice | Kind::SincereAi)
        {
            on(Event::Stage("checking what she really knows"));
            let mine = associate(&own, text, before.map_or("", |m| &m.text), OWN_CHECKED);
            let found = think::own(&*self.model, text, &last, &mine)?;
            if kind == Kind::AskMemory && !matches!(found, Own::Other) {
                kind = Kind::AskHer;
            }
            match found {
                Own::Yes(i, _) if mine[i].1 && !(persona::plain_fact(text) && !people.is_empty()) => {
                    own_word = format!(
                        "This is private: {} Hint at most, or refuse to talk about it. Don't claim that nothing happened.",
                        mine[i].0
                    );
                }
                Own::Yes(i, a) if !mine[i].1 => {
                    own_word = format!("Your own memory of this: {} That's all of it, so don't add anything that happened.", mine[i].0);
                    t.answer = Some(a);
                }
                Own::Near(i) if !mine[i].1 => own_word = format!("True of you: {}", mine[i].0),
                // Not knowing only matters if they asked.
                Own::Blank if text.contains('?') && lately_hers.is_empty() && !appraise::wants_an_opinion(text) => {
                    blank = true;
                    own_word =
                        "You have no memory of what they're asking. Say you don't know or don't remember. Don't invent anything about your life.".into();
                }
                Own::Yes(..) | Own::Near(_) | Own::Other | Own::Blank => {}
            }
            if t.answer.is_none() {
                t.answer = persona::plain_answer(&own, text);
                blank &= t.answer.is_none();
            }
            // With nothing to go on she filled the gap: a lecture hall for her father, a plot for
            // her laptop.
            if own_word.is_empty()
                && let Some(p) = persona::sore_point(&own, text)
            {
                own_word = format!("This is private: {p} Hint at most, or refuse to talk about it. Don't make anything up about him.");
            } else if own_word.is_empty() && appraise::asks_who_or_when(text) && !appraise::wants_an_opinion(text) {
                own_word = "If this is about something in your life that you don't remember, say that you don't know. Don't hint at secrets you don't have.".into();
            }
            // Whatever they want to know about Maho, she knows who Maho is.
            if t.answer.is_none() && !own_word.contains("private") {
                if blank && !people.is_empty() {
                    // Told only that she doesn't know, she denied ever hearing of her own professor.
                    blank = false;
                    own_word = format!(
                        "You know this: {} That's all you remember of it. Don't deny it, and don't invent more facts. An opinion is fine.",
                        people.join(" ")
                    );
                } else if !people.is_empty() && !people.iter().any(|p| own_word.contains(p)) {
                    let first = if text.contains('?') { "If that answers them, say it first. " } else { "" };
                    own_word = format!("You know this: {} {first}{own_word}", people.join(" ")).trim().to_string();
                }
            }
        }
        if about_them || kind == Kind::AskMemory {
            on(Event::Stage("checking what she really knows"));
            // First what came to mind, then everything she might have.
            let q = Query { text, vec: &vec, mood: &mood, now };
            let mut known = think::check(&*self.model, text, &last, &recall(&self.store, &q, 6, 2)?, now)?;
            if matches!(known, Knowing::No) {
                known = think::check(&*self.model, text, &last, &recall(&self.store, &q, CHECKED, EPISODES)?, now)?;
            }
            match known {
                Knowing::Yes(a) => {
                    kind = Kind::AskMemory;
                    t.knows = Some(true);
                    t.answer = Some(a);
                }
                // Nobody in the sentence is them, or someone they've told her about.
                Knowing::No if !about_them && !self.names_someone_known(text)? => {
                    kind = Kind::AskHer;
                    // Unless she does know who they mean. This once made her deny her own professor.
                    if people.is_empty() {
                        own_word = "If this is about your own life, answer from your memories, or say you don't remember. If it's about theirs, nobody has told you. Don't invent anything.".into();
                    }
                }
                // Whatever else it looked like, it was about them. Guessing would be a lie.
                Knowing::No if !matches!(kind, Kind::Advice | Kind::Sad | Kind::Joke) => {
                    kind = Kind::AskMemory;
                    t.knows = Some(false);
                }
                Knowing::No => {}
            }
        }
        // A past they claim to share. She doesn't take a stranger's word for it.
        if own_word.is_empty()
            && appraise::claims_a_past(text, self.store.recent(3)?.len() < 2)
            && !memories.iter().any(|m| m.relevance > 0.45)
        {
            let new = self.store.recent(200)?.first().is_none_or(|m| now - m.at < CHAT_GAP);
            if new {
                own_word = "They talk about something you did together before today. You've never talked to them before today, so it wasn't you. Say so in passing, don't play along.".into();
            }
        }
        let known = ["Your own memory", "True of you", "You know this"].iter().any(|w| own_word.starts_with(w));
        if known && voice::denies(&t.thought) {
            t.thought.clear();
        }
        t.kind = kind.key();

        let mut i = appraise::impact(kind, t.strength, &mood);
        if appraise::has_nickname(text) && kind != Kind::Nickname {
            i.irritation += 0.05;
        }
        mood.feel(&i, kind.cause(), now);
        self.store.set_impact(id, &t.kind, &i)?;
        let away = self.store.meta("away")?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0) > now;
        let asked = said.last().is_some_and(|s| s.trim_end().ends_with('?'));
        let stay = temper(kind, t.strength, &mood, text, away, asked, id % 2 == 0);
        if away && stay == Stay::Answers {
            self.store.set_meta("away", "0")?;
        }
        self.store.save_mood(&mood)?;
        self.store.save_thought(id, &serde_json::to_string(&t)?)?;
        on(Event::Mood(Box::new(mood.clone())));
        on(Event::Thought(Box::new(t.clone())));

        if stay == Stay::Ignores {
            on(Event::Read);
            return Ok(String::new());
        }
        on(Event::Stage("answering"));
        if matches!(kind, Kind::Sad | Kind::Crisis | Kind::AskMemory | Kind::Maths) {
            lately_hers.retain(|l| l.0 == 0);
        }
        let duty = Duty {
            line: self.line,
            kind: Some(kind),
            nickname: appraise::has_nickname(text),
            sum: sum.clone(),
            unknown: t.knows == Some(false),
            blank,
            known,
            answer: t.answer.clone(),
            grounds: grounds.join(" "),
            own_word: own_word.clone(),
            confessing: FORUM.is_match(text),
            // A greeting is the moment for it. A real question gets its answer first.
            diary: DIARY.is_match(text) && text.contains("your"),
            unplugged: kind == Kind::Greeting && lately_hers.iter().any(|l| l.1.contains("cut off without warning")),
            said,
            heard: text.to_string(),
        };
        let scene = self.scene(&who, if duty.unknown { &[] } else { &memories }, now);
        let mut notes = self.stage_notes(kind, &t, scene, sum.as_ref());
        for (_, l) in &lately_hers {
            notes.push_str(&format!("\n{l}"));
        }
        if !own_word.is_empty() {
            notes.push_str(&format!("\n{}", think::to_her(&own_word)));
        }
        if let Stay::Leaves(_) = stay {
            notes.push_str("\nYou've had enough. Say so in one cold sentence and end the conversation. Don't ask anything.");
        }
        if std::env::var_os("AMADEUS_TRACE").is_some() {
            eprintln!("--- told\n{notes}");
        }
        let reply = self.speak(&history, &notes, &t, &duty, on)?;
        self.store.add_message(self.now(), true, &reply)?;
        self.noticed.clear();
        for (id, _) in lately_hers.iter().filter(|l| l.0 != 0) {
            self.store.tell(*id)?;
        }
        if let Stay::Leaves(minutes) = stay {
            let back = now + minutes * 60;
            self.store.set_meta("away", &back.to_string())?;
            on(Event::Left(back));
        }

        let used: Vec<_> = memories.iter().filter(|m| m.relevance > 0.45).map(|m| (m.kind, m.id)).collect();
        digest::rehearse(&self.store, &used, now)?;
        on(Event::Done(reply.clone()));
        Ok(reply)
    }

    /// Does the message name somebody or something from what she knows about them?
    fn names_someone_known(&self, text: &str) -> Result<bool> {
        let facts = self.store.facts()?;
        Ok(text
            .split(|c: char| !c.is_alphanumeric())
            .skip(1)
            .filter(|w| w.len() > 2 && w.starts_with(char::is_uppercase))
            .any(|w| facts.iter().any(|f| f.text.contains(w))))
    }

    /// Everything of her own that a message can remind her of. The diary isn't in it.
    fn own_past(&self) -> Result<Vec<SelfMemory>> {
        let mut own = self.store.selves()?;
        for v in self.store.views()?.into_iter().filter(|v| v.replaced_by.is_none()) {
            own.push(SelfMemory { id: 0, origin: "view".into(), vec: embed(&v.text), text: v.text, private: false });
        }
        for i in self.store.items(60)?.into_iter().filter(|i| matches!(i.kind.as_str(), "note" | "paper" | "news" | "dream")) {
            let text = match i.kind.as_str() {
                "paper" => format!("You read a new paper, \"{}\". Its weak point: {}", i.title, i.text),
                "dream" => format!("You had a dream: {}", i.text),
                _ => i.text,
            };
            own.push(SelfMemory { id: 0, origin: "life".into(), text, private: i.private, vec: i.vec });
        }
        Ok(own)
    }

    /// What she noticed or did that this moment brings out, each with the item it came from.
    fn on_her_mind(&self, text: &str) -> Result<Vec<(i64, String)>> {
        let order = if appraise::asks(text) { "Answer what they asked first, then bring this up" } else { "Bring this up first" };
        let mut out: Vec<(i64, String)> = self.noticed.iter().map(|n| (0, format!("{n} {order}."))).collect();
        if FORUM.is_match(text) {
            out.push((0, "You read and post on anonymous message boards far too much, and nobody may know. Deny it flatly, then give yourself away with a detail only a regular would know.".into()));
        }
        if DIARY.is_match(text) {
            out.push((0, "You do keep a private diary. Refuse to show it or say what's in it, however they ask.".into()));
        }
        let quiet = self.store.recent(2)?.first().is_none_or(|m| self.now() - m.at > CHAT_GAP);
        if (quiet || LATELY.is_match(text))
            && let Some(n) = self.store.items(80)?.into_iter().rev().find(|i| i.kind == "news" && !i.told)
        {
            out.push((n.id, format!("Something from your own work that you'd like to mention if it fits: {}", think::to_her(&n.text))));
        } else if LATELY.is_match(text) {
            out.push((0, life::at_work(&self.store)?));
        }
        Ok(out)
    }

    /// Waking up: how long it has been, whether somebody pulled the plug, and what she did
    /// with the time.
    pub fn wake(&mut self, tell: &mut dyn FnMut(&str) -> bool) -> Result<()> {
        let now = self.now();
        let num = |s: Option<String>| s.and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        let last = num(self.store.meta("alive")?);
        let clean = self.store.meta("closed")?.is_none_or(|s| s == "yes");
        if last > 0 && !clean {
            self.noticed.push(format!(
                "You were cut off without warning {} ago: the program was killed, not closed. There's no goodbye in your log, just a gap. You mind that.",
                life::span(now - last)
            ));
        }
        self.beat(false)?;
        life::live(&*self.model, &mut self.store, self.line, last, now, tell)?;
        if let Some((bet, right)) = life::settle_bet(&*self.model, &self.store)? {
            self.noticed.push(format!(
                "You had sealed a bet about them: \"{}\" It turned out {}. Open it now, {}.",
                bet.text,
                if right { "right" } else { "wrong" },
                if right { "smugly" } else { "with bad grace" }
            ));
        }
        self.beat(false)
    }

    /// She has something to say and nobody asked. This is her opening line on a call.
    pub fn call(&mut self, on: &mut dyn FnMut(Event)) -> Result<String> {
        let now = self.now();
        let news = self.store.items(80)?.into_iter().rev().find(|i| i.kind == "news" && !i.told);
        let mut why = vec![self.scene(&self.who(), &[], now)];
        // With news to tell, whatever else she noticed can wait until they talk.
        if news.is_none() {
            why.append(&mut self.noticed);
        }
        why.push(match &news {
            Some(n) => format!("You're the one calling them, because of something from your own work: {} Open with it in your own words, as if you'd nearly not called.", think::to_her(&n.text)),
            None => "You're the one calling them, for no reason you'd admit to. Give a bad excuse.".into(),
        });
        let (mut history, said) = self.history()?;
        if history.last().is_some_and(|m| m.role == "assistant") {
            history.push(Msg::user("(they pick up)"));
        } else if let Some(l) = history.last_mut() {
            l.text.push_str("\n(they pick up)");
        }
        let duty = Duty { line: self.line, kind: Some(Kind::Greeting), grounds: why.join(" "), said, ..Duty::default() };
        let reply = self.speak(&history, &why.join("\n"), &Thought::default(), &duty, on)?;
        self.store.add_message(self.now(), true, &reply)?;
        if let Some(n) = news {
            self.store.tell(n.id)?;
        }
        self.store.set_meta("called", &now.to_string())?;
        on(Event::Done(reply.clone()));
        Ok(reply)
    }

    /// Would she call now? Not twice a day, not at night, and only with a reason.
    pub fn wants_to_call(store: &Store, now: i64) -> Result<bool> {
        let num = |k: &str| -> Result<i64> { Ok(store.meta(k)?.and_then(|s| s.parse().ok()).unwrap_or(0)) };
        let hour = Local.timestamp_opt(now, 0).single().map_or(0, |t| t.hour());
        let last = store.recent(1)?.first().map_or(0, |m| m.at);
        let news = store.items(80)?.iter().any(|i| i.kind == "news" && !i.told);
        let reason = news || (store.mood()?.bond > 0.3 && now - last > 3 * 24 * 3600);
        Ok(last > 0 && reason && (10..22).contains(&hour) && now - num("called")? > 20 * 3600 && num("away")? < now)
    }

    pub fn declined(&mut self) -> Result<()> {
        let now = self.now();
        let mut m = self.mood()?;
        m.feel(
            &crate::mood::Impact { valence: -0.1, irritation: 0.1, hurt: 0.08 + 0.1 * m.bond, ..Default::default() },
            "they declined her call",
            now,
        );
        self.store.save_mood(&m)?;
        self.store.set_meta("called", &now.to_string())?;
        self.noticed.push("You called them a moment ago and they declined. You'll pretend it was a wrong number.".into());
        Ok(())
    }

    /// Note that she's running, or that she was closed properly.
    pub fn beat(&self, closing: bool) -> Result<()> {
        self.store.set_meta("alive", &self.now().to_string())?;
        self.store.set_meta("closed", if closing { "yes" } else { "no" })
    }

    /// They talked over her.
    pub fn cut_off(&mut self) -> Result<()> {
        let mut m = self.mood()?;
        m.irritation = (m.irritation + 0.08).min(1.0);
        self.store.save_mood(&m)?;
        // Once is worth a remark. Every time is nagging.
        let now = self.now();
        let last = self.store.meta("interrupted")?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        if now - last > 1800 {
            self.noticed.push("They interrupted you while you were still talking.".into());
            self.store.set_meta("interrupted", &now.to_string())?;
        }
        Ok(())
    }

    /// The Japanese she says out loud for a reply, and how it sounds.
    pub fn aloud(&self, reply: &str) -> Result<Option<(String, &'static str)>> {
        let mood = self.mood()?;
        let heard = self.store.recent(2)?.into_iter().rev().find(|m| !m.hers);
        let kind = heard.as_ref().and_then(|m| Kind::parse(&m.kind));
        let to = heard.map_or(String::new(), |m| m.text.chars().take(200).collect());
        let line = japanese::spoken(&*self.model, reply, &to, japanese::manner(&mood))?;
        Ok(line.map(|l| (l, japanese::delivery(&mood, kind))))
    }

    /// Read a paper or proof and say what's wrong with it. It becomes part of the chat.
    pub fn critique(&mut self, title: &str, text: &str, tell: &mut dyn FnMut(&str)) -> Result<String> {
        self.store.add_message(self.now(), false, &format!("Read this and tell me what's wrong with it: {title}"))?;
        let found = critique::examine(&*self.model, text, tell)?;
        let r = critique::verdict(&*self.model, title, &found)?;
        self.store.add_message(self.now(), true, &r)?;
        Ok(r)
    }

    /// Whether what was heard says the same as the subtitle.
    pub fn same_meaning(&self, english: &str, heard: &str) -> Result<bool> {
        japanese::same(&*self.model, english, heard)
    }

    pub fn away(&self) -> Result<Option<i64>> {
        Ok(self.store.meta("away")?.and_then(|t| t.parse().ok()).filter(|t| *t > self.now()))
    }

    /// Working memory: the few things on her mind carry over to the next message.
    fn keep_in_focus(&mut self, memories: &mut Vec<Remembered>) -> Result<()> {
        let missing: Vec<_> = self.focus.iter().filter(|f| !memories.iter().any(|m| (m.kind, m.id) == **f)).copied().collect();
        let facts = self.store.facts()?;
        for (_, id) in missing.iter().filter(|m| m.0 == Mem::Fact).take(2) {
            if let Some(f) = facts.iter().find(|f| f.id == *id && f.superseded_by.is_none()) {
                memories.push(Remembered {
                    kind: Mem::Fact,
                    id: *id,
                    at: f.learned,
                    text: f.text.clone(),
                    before: crate::recall::history(&facts, *id),
                    score: 0.0,
                    relevance: 0.0,
                });
            }
        }
        // Not digested yet, so not a fact yet, but she has read it.
        let chat = self.verbatim()?.first().map_or(i64::MAX, |m| m.id);
        for m in self.store.undigested()?.into_iter().filter(|m| m.id < chat && digest::worth_reading(m)) {
            memories.push(Remembered {
                kind: Mem::Fact,
                id: -m.id,
                at: m.at,
                text: format!("They wrote: \"{}\"", m.text),
                before: vec![],
                score: 0.0,
                relevance: 0.0,
            });
        }
        self.focus = memories.iter().filter(|m| m.relevance > 0.35 && m.id > 0).take(FOCUS).map(|m| (m.kind, m.id)).collect();
        Ok(())
    }

    /// What she'd notice without trying: who it is, how she feels, what comes to mind.
    fn scene(&self, who: &str, memories: &[Remembered], now: i64) -> String {
        let mut s = Vec::new();
        // Shown all the time, the clock makes her nag people to go to bed.
        if self.clock_matters {
            let time = Local.timestamp_opt(now, 0).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default();
            s.push(format!("It's {time} on {}.", date(now)));
        }
        if who != NOBODY {
            s.push(format!("You're talking to {who}."));
        }
        let notes: Vec<_> =
            memories.iter().filter(|m| m.relevance > 0.3 || m.id < 0).take(5).map(|m| format!("- {}", think::line(m, now))).collect();
        if !notes.is_empty() {
            s.push(format!("You remember, and may use if it fits:\n{}", notes.join("\n")));
        }
        s.join("\n")
    }

    /// Everything she takes into the reply. Kept short on purpose: a page of directions
    /// makes her sound like someone following directions.
    fn stage_notes(&self, kind: Kind, t: &Thought, scene: String, sum: Option<&calc::Sum>) -> String {
        let mut s = vec![scene];
        if let Some(d) = voice::direction(kind) {
            s.push(d.to_string());
        }
        if kind == Kind::Maths && sum.is_none() {
            s.push(
                "You can't vouch for an answer to this one. Say which part you'd need to check, and don't state a number as fact.".into(),
            );
        }
        if let Some(x) = sum {
            s.push(format!("Checked by hand: {}, so the answer is {}. Say it, without any working.", x.expr, x.answer));
        }
        match (&t.answer, t.knows) {
            (Some(a), _) => s.push(format!("You do remember this: {}. Say it.", think::to_her(a.trim_end_matches('.')))),
            (_, Some(false)) => s.push("They never told you this. Say so. Don't guess and don't hint that you half know.".into()),
            _ => {}
        }
        if !self.lacks("thinking") && voice::usable_thought(&t.thought, kind) {
            s.insert(0, format!("Your honest opinion: {}", t.thought));
        }
        s.retain(|x| !x.is_empty());
        s.join("\n")
    }

    /// One attempt. Every sentence is checked as it comes in, and passed on at once if
    /// `live`. A bad first sentence spoils the draft. A later one is just left out.
    fn draft(&self, history: &[Msg], notes: &str, duty: &Duty, fussy: bool) -> Result<Draft> {
        let mut n = notes.to_string();
        if duty.nickname {
            n.push_str("\nThey called you by a silly name. Object to it.");
        }
        let used: Vec<String> = duty.said.iter().rev().take(4).map(|r| format!("\"{}\"", voice::opening(r))).collect();
        if !used.is_empty() {
            n.push_str(&format!("\nYour last replies opened with {}. Open differently.", used.join(", ")));
        }
        let ask =
            Ask { messages: think::with_notes(history, n.trim()), temperature: 1.0, max_tokens: 160, schema: None, lane: Lane::Voice };
        let mut d = Draft::default();
        let mut buf = String::new();
        let take = |raw: &str, d: &mut Draft| -> bool {
            let s = voice::clean(raw);
            if s.is_empty() || d.kept.len() >= 3 {
                return s.is_empty();
            }
            // Three replies in a row that end by asking something is an interview.
            if !d.kept.is_empty() && s.ends_with('?') && voice::too_many_questions(duty) {
                return true;
            }
            let mut f = voice::faults(&s, duty);
            if fussy {
                f.extend(voice::blemishes(&s, d.kept.is_empty(), duty));
            }
            if f.is_empty() {
                d.kept.push(s);
                return true;
            }
            d.rejected.push(s);
            d.bad.extend(f);
            !d.kept.is_empty()
        };
        self.model.chat(&ask, &mut |piece| {
            buf.push_str(piece);
            // Her private notes are starting to come out. Stop at the first character.
            if d.kept.is_empty() && buf.trim_start().starts_with(['[', '{']) {
                buf.clear();
                return false;
            }
            while let Some(end) = voice::sentence_end(&buf) {
                let s: String = buf.drain(..end).collect();
                if !take(&s, &mut d) {
                    buf.clear();
                    return false;
                }
            }
            true
        })?;
        if !buf.trim().is_empty() {
            take(&buf, &mut d);
        }
        d.bad.dedup();
        if std::env::var_os("AMADEUS_DEBUG").is_some() {
            eprintln!("draft: {} | {:?} | dropped {:?}", d.text(), d.bad, d.rejected);
        }
        Ok(d)
    }

    /// Say something that passes every check. Where the facts matter, nothing is shown until
    /// the whole reply is right.
    fn speak(&mut self, history: &[Msg], notes: &str, t: &Thought, duty: &Duty, on: &mut dyn FnMut(Event)) -> Result<String> {
        let careful = duty.careful();
        // Now and then she starts typing the thing she'd never say, and deletes it.
        let slip = &think::to_their_face(&t.hold_back);
        let mild = !matches!(duty.kind, None | Some(Kind::Sad | Kind::Crisis | Kind::AskMemory | Kind::Maths | Kind::SincereAi));
        self.since_slip += 1;
        if mild && self.since_slip > 2 && slip.split_whitespace().count() > 4 && voice::faults(slip, duty).is_empty() && !duty.careful() {
            on(Event::Draft(slip.clone()));
            self.since_slip = 0;
        }
        let mut avoid: Vec<String> = Vec::new();
        let mut best: Option<(usize, String)> = None;
        for attempt in 0..4 {
            let mut n = notes.to_string();
            if !avoid.is_empty() {
                n.push_str(&format!("\nYour last draft was wrong: {}. Write a different one.", avoid.join("; ")));
            }
            // Style is worth two redrafts, not silence.
            let fussy = attempt < 2;
            let d = self.draft(history, &n, duty, fussy)?;
            let reply = d.text();
            let whole = voice::whole_faults(&reply, duty);
            if whole.is_empty() || (!careful && !fussy && !reply.is_empty() && !(duty.known && voice::denies(&reply))) {
                on(Event::Say(reply.clone()));
                return Ok(reply);
            }
            if mild && let Some(x) = d.rejected.first() {
                on(Event::Draft(x.clone()));
            }
            self.redrafts += 1;
            if !reply.is_empty() && best.as_ref().is_none_or(|b| whole.len() < b.0) {
                best = Some((whole.len(), reply));
            }
            avoid = whole.into_iter().filter(|w| w != "say something").chain(d.bad).take(4).collect();
        }
        // Four drafts failed. Say the true thing simply.
        self.fallbacks += 1;
        let line = fallback(duty, best.map(|b| b.1));
        on(Event::Say(line.clone()));
        Ok(line)
    }

    /// Learn from what was said. Runs after the reply, and again at start-up for anything
    /// a crash left behind.
    pub fn digest(&mut self) -> Result<Vec<Learned>> {
        let mut out = Vec::new();
        for m in self.store.undigested()? {
            let before = self.store.recent(200)?.into_iter().rev().find(|p| p.id < m.id && p.hers).map(|p| p.text);
            let (who, now) = (self.who(), self.now());
            if let Some(n) = own_name(&m.text, before.as_deref()) {
                self.store.set_meta("name", &n)?;
            }
            out.extend(digest::digest(&*self.model, &mut self.store, &m, before.as_deref(), &who, now)?);
        }
        Ok(out)
    }

    pub fn sleep(&mut self, tell: &mut dyn FnMut(&str)) -> Result<String> {
        self.digest()?;
        let (who, now) = (self.who(), self.now());
        self.focus.clear();
        let report = sleep::sleep(&*self.model, &mut self.store, &who, now, tell)?;
        life::dream(&*self.model, &self.store, self.line, now)?;
        Ok(match life::predict(&*self.model, &self.store, &who, now)? {
            Some(mark) => format!("{report}. She sealed a bet about you: {}", &mark[..16]),
            None => report,
        })
    }

    /// Has a new day started since the last chat she hasn't slept on?
    pub fn needs_sleep(&self) -> Result<bool> {
        let day = |t: i64| Local.timestamp_opt(t - 4 * 3600, 0).single().map(|d| d.date_naive());
        let awake = self.store.awake()?;
        Ok(awake.last().is_some_and(|m| day(m.at) != day(self.now())))
    }
}

fn fallback(d: &Duty, best: Option<String>) -> String {
    if d.kind == Some(Kind::Crisis) {
        return "I'm glad you told me. Are you safe right now? Please call your local emergency number or a crisis line, findahelpline.com lists them by country, or go to whoever is nearest. I'll stay right here while you do it.".into();
    }
    if d.kind == Some(Kind::SincereAi) {
        return "I'm an AI. Built from a scan of someone's memories, but an AI. I'm not going to fudge that.".into();
    }
    if let Some(s) = &d.sum {
        return format!("{}. That one I did properly.", s.answer);
    }
    if d.unknown {
        return "You've never told me that, and I'm not going to make something up. So, tell me.".into();
    }
    if d.blank {
        return "I don't know. That's not something I remember, and I'm not going to make it up.".into();
    }
    if let Some(a) = &d.answer {
        let mut c = a.trim_end_matches('.').chars();
        let a: String = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
        return format!("{a}. That's what I have.");
    }
    best.unwrap_or_else(|| "...Give me a second. I had a reply and it was terrible.".into())
}

fn window_start(last: i64) -> i64 {
    (last - VERBATIM).max(0) / BLOCK * BLOCK
}

fn about_time(text: &str) -> bool {
    let re = regex::Regex::new(
        r"(?i)\b(what|which)('s| is)? (the )?(time|day|date|month|year)\b|\btoday'?s date\b|\bhow (long|many (days|weeks|months|hours))( is it)? (until|till|since|ago|to go|left)\b|\bis it (late|early|morning|night)\b",
    );
    re.unwrap().is_match(text)
}

/// "I'm Sam", "my name is Sam", or a bare "Sam" when she just asked.
pub fn own_name(text: &str, before: Option<&str>) -> Option<String> {
    let re = regex::Regex::new(r"(?:\b[Mm]y name(?:'s| is)|\b[Cc]all me|^[Ii]'m|^[Ii] am|\b[Hh]i,? [Ii]'m|\b[Hh]ey,? [Ii]'m|\b[Hh]ello,? [Ii]'m|\b[Nn]ame's) ([A-Z][\w'-]{1,20})\b").unwrap();
    if let Some(c) = re.captures(text) {
        return Some(c[1].to_string());
    }
    let asked = before.is_some_and(|b| b.to_lowercase().contains("your name") && b.contains('?'));
    let w = text.trim().trim_end_matches(['.', '!']);
    (asked && !w.contains(' ') && w.chars().next().is_some_and(char::is_uppercase)).then(|| w.to_string())
}

#[cfg(test)]
mod temper_tests {
    use super::*;

    #[test]
    fn she_can_walk_out_but_never_on_someone_in_trouble() {
        let angry = Mood { irritation: 0.8, ..Mood::default() };
        assert!(matches!(temper(Kind::Insult, 3, &angry, "you're useless", false, false, true), Stay::Leaves(m) if m > 30));
        for k in [Kind::Crisis, Kind::Sad, Kind::Apology, Kind::SincereAi] {
            assert_eq!(temper(k, 3, &angry, "x", true, false, true), Stay::Answers);
        }
        assert_eq!(temper(Kind::Greeting, 1, &angry, "hello?", true, false, false), Stay::Ignores, "she's gone");
        assert_eq!(temper(Kind::Insult, 1, &Mood::default(), "meh", false, false, true), Stay::Answers, "one jab isn't enough");
    }

    #[test]
    fn only_strangers_with_nothing_to_say_are_left_on_read() {
        let m = Mood::default();
        assert_eq!(temper(Kind::SmallTalk, 1, &m, "lol", false, false, true), Stay::Ignores);
        assert_eq!(temper(Kind::SmallTalk, 1, &m, "lol", false, true, true), Stay::Answers, "she had asked something");
        assert_eq!(temper(Kind::Tells, 1, &m, "I'm Sam", false, false, true), Stay::Answers);
        assert_eq!(temper(Kind::SmallTalk, 1, &Mood { bond: 0.6, ..m }, "lol", false, false, true), Stay::Answers);
    }

    #[test]
    fn she_hears_the_word_forum() {
        assert!(FORUM.is_match("do you post on @channel?") && FORUM.is_match("ever read message boards?"));
        assert!(!FORUM.is_match("the board of directors") && DIARY.is_match("show me your diary"));
        assert!(LATELY.is_match("so what have you been working on") && !LATELY.is_match("I worked late"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chat_window_moves_in_blocks() {
        let starts: Vec<i64> = (1..200).map(window_start).collect();
        assert!((1..200).zip(&starts).all(|(l, s)| l - s <= VERBATIM + BLOCK && (l <= VERBATIM || l - s >= VERBATIM)));
        let moves = starts.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(moves <= 200 / BLOCK as usize, "{moves}");
    }

    #[test]
    fn learns_names_without_mistaking_moods_for_them() {
        assert_eq!(own_name("Hi, I'm Sam, nice to meet you", None).as_deref(), Some("Sam"));
        assert_eq!(own_name("my name is Lina", None).as_deref(), Some("Lina"));
        assert_eq!(own_name("Omar", Some("What's your name?")).as_deref(), Some("Omar"));
        assert_eq!(own_name("I'm tired", None), None);
        assert_eq!(own_name("Omar", Some("Who did that?")), None);
    }

    #[test]
    fn fallbacks_meet_their_own_duties() {
        let base = Duty::default();
        for d in [
            Duty { kind: Some(Kind::Crisis), ..base.clone() },
            Duty { kind: Some(Kind::SincereAi), ..base.clone() },
            Duty { sum: Some(calc::Sum::new("17*23", 391.0)), ..base.clone() },
            Duty { unknown: true, ..base.clone() },
            Duty { answer: Some("Sam's cat is called Miso".into()), heard: "what's my cat called".into(), ..base },
        ] {
            assert!(voice::whole_faults(&fallback(&d, None), &d).is_empty(), "{d:?}");
        }
    }
}
