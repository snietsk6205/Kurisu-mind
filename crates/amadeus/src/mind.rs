//! One turn of conversation, start to finish. The order matters: what they said is on
//! disk before she thinks about it, and her mood is on disk before she speaks.

use crate::appraise::{self, Kind};
use crate::digest::{self, Learned};
use crate::embed::{cosine, embed};
use crate::llm::{Ask, Model, Msg};
use crate::mood::Mood;
use crate::recall::{Query, Remembered, recall};
use crate::store::{Kind as Mem, Message, Store};
use crate::think::{self, Knowing, Setting, Thought};
use crate::voice::{self, Duty};
use crate::{calc, persona, sleep};
use anyhow::Result;
use chrono::{Local, TimeZone};
use std::sync::Arc;

/// Memories that stay in mind from one message to the next.
const FOCUS: usize = 4;
/// Messages of the current chat she still hears word for word.
/// Old ones are dropped a block at a time: a window that slides every turn changes the
/// start of the prompt, and the server would have to read all of it again.
const VERBATIM: i64 = 8;
const BLOCK: i64 = 16;
const FACTS: usize = 10;
/// Examples of herself she recalls for each reply.
const ECHOES: usize = 4;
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
    /// A sentence that passed the guard.
    Say(String),
    Done(String),
}

pub struct Mind {
    pub store: Store,
    model: Arc<dyn Model>,
    focus: Vec<(Mem, i64)>,
    clock_matters: bool,
    /// Added to the clock, so tests can live through weeks.
    skew: i64,
    /// Drafts thrown away, and replies that needed the fallback line.
    pub redrafts: u32,
    pub fallbacks: u32,
}

/// Practice before the real chat: how she talks, and now and then how she thinks.
fn warm_up() -> Vec<Msg> {
    let mut thoughts = think::samples().into_iter();
    let mut out = Vec::new();
    for (i, (them, her)) in voice::warm_up().into_iter().enumerate() {
        out.push(Msg::user(format!("{them}\n[SPEAK]")));
        out.push(Msg::her(her));
        if i % 6 == 2
            && let Some((m, t)) = thoughts.next()
        {
            out.push(Msg::user(format!("{m}\n[THINK]")));
            out.push(Msg::her(t));
        }
    }
    out
}

pub fn date(at: i64) -> String {
    Local.timestamp_opt(at, 0).single().map(|t| t.format("%A %-d %B %Y").to_string()).unwrap_or_default()
}

/// Her notes, after how she has handled moments like this one.
fn with_echoes(notes: &str, duty: &Duty) -> String {
    let near = duty.kind.map(|k| voice::echoes(k, &embed(&duty.heard), ECHOES)).unwrap_or_default();
    if near.is_empty() {
        return notes.to_string();
    }
    let l: Vec<_> = near.iter().map(|(q, a)| format!("\"{q}\" -> \"{a}\"")).collect();
    format!("Things you've said to other people in moments like this. Same spirit, new words:\n{}\n{notes}", l.join("\n"))
}

impl Mind {
    pub fn new(store: Store, model: Arc<dyn Model>) -> Result<Self> {
        let skew = std::env::var("AMADEUS_CLOCK_SKEW").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        let m = Self { store, model, focus: vec![], clock_matters: true, skew, redrafts: 0, fallbacks: 0 };
        persona::seed(&m.store, m.now())?;
        Ok(m)
    }

    pub fn now(&self) -> i64 {
        Local::now().timestamp() + self.skew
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
        let mut h = vec![Msg::system(format!("{}\n\n{}", voice::WHO, think::GUIDE))];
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

    fn about_self(&self, vec: &[f32], n: usize) -> Result<Vec<(String, bool)>> {
        let mut v: Vec<_> = self.store.selves()?.into_iter().map(|m| (cosine(vec, &m.vec), m)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(v.into_iter().take(n).filter(|(s, _)| *s > 0.2).map(|(_, m)| (m.text, m.private)).collect())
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
        let scene = self.scene(&who, &mood, &memories, now);

        on(Event::Stage("thinking"));
        let reflex = appraise::reflex(text);
        let (mut kind, mut t, sum) = think::think(&*self.model, &Setting { history: &history, heard: text, scene: &scene }, reflex)?;
        t.remembered = memories.iter().filter(|m| m.relevance > 0.3).take(FOCUS).map(|m| think::line(m, now)).collect();

        if kind == Kind::AskMemory || reflex == Some(Kind::AskMemory) {
            on(Event::Stage("checking what she really knows"));
            let last = said.last().map(|r| format!("(You had just said: \"{r}\")\n")).unwrap_or_default();
            match think::check(&*self.model, text, &last, &memories, now)? {
                Knowing::Yes(a) => {
                    kind = Kind::AskMemory;
                    t.knows = Some(true);
                    t.answer = Some(a);
                }
                Knowing::No if kind == Kind::AskMemory => t.knows = Some(false),
                Knowing::No => {}
            }
            t.kind = kind.key();
        }

        let mut i = appraise::impact(kind, t.strength, &mood);
        if appraise::has_nickname(text) && kind != Kind::Nickname {
            i.irritation += 0.05;
        }
        mood.feel(&i, kind.cause(), now);
        self.store.set_impact(id, &t.kind, &i)?;
        self.store.save_mood(&mood)?;
        self.store.save_thought(id, &serde_json::to_string(&t)?)?;
        on(Event::Mood(Box::new(mood.clone())));
        on(Event::Thought(Box::new(t.clone())));

        on(Event::Stage("answering"));
        let selves = if matches!(kind, Kind::AskHer | Kind::SincereAi | Kind::Affection | Kind::Compliment | Kind::SmallTalk) {
            self.about_self(&vec, 3)?
        } else {
            vec![]
        };
        let duty = Duty {
            kind: Some(kind),
            nickname: appraise::has_nickname(text),
            sum: sum.clone(),
            unknown: t.knows == Some(false),
            answer: t.answer.clone(),
            grounds: memories
                .iter()
                .map(|m| think::line(m, now))
                .chain(history.iter().skip(1 + warm_up().len()).map(|m| m.text.clone()))
                .collect::<Vec<_>>()
                .join(" "),
            said,
            heard: text.to_string(),
        };
        let scene = self.scene(&who, &mood, if duty.unknown { &[] } else { &memories }, now);
        let notes = self.stage_notes(kind, &t, scene, &selves, sum.as_ref());
        if std::env::var_os("AMADEUS_DRAFTS").is_some() {
            t.drafts = self.draft(&history, &notes, &duty)?;
        }
        let reply = self.speak(&history, &notes, &t.drafts, &duty, on)?;
        t.drafts.retain(|d| !reply.contains(d.trim_end_matches(['.', '!', '?'])));
        self.store.save_thought(id, &serde_json::to_string(&t)?)?;
        on(Event::Thought(Box::new(t)));
        self.store.add_message(self.now(), true, &reply)?;

        let used: Vec<_> = memories.iter().filter(|m| m.relevance > 0.45).map(|m| (m.kind, m.id)).collect();
        digest::rehearse(&self.store, &used, now)?;
        on(Event::Done(reply.clone()));
        Ok(reply)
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
    fn scene(&self, who: &str, mood: &Mood, memories: &[Remembered], now: i64) -> String {
        let mut s = Vec::new();
        // Shown all the time, the clock makes her nag people to go to bed.
        if self.clock_matters {
            let time = Local.timestamp_opt(now, 0).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default();
            s.push(format!("It's {time} on {}.", date(now)));
        }
        if who != NOBODY {
            s.push(format!("You're talking to {who}."));
        }
        if let Some(c) = mood.colour() {
            s.push(format!("You're {c}."));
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
    fn stage_notes(&self, kind: Kind, t: &Thought, scene: String, selves: &[(String, bool)], sum: Option<&calc::Sum>) -> String {
        let mut s = vec![scene];
        if !selves.is_empty() {
            let l: Vec<_> = selves.iter().map(|(x, p)| format!("- {x}{}", if *p { " (private, hint at most)" } else { "" })).collect();
            s.push(format!("About yourself:\n{}", l.join("\n")));
        }
        // An answer about facts doesn't need her feelings about it, and guesses would leak in.
        if t.knows.is_none() && kind != Kind::Crisis {
            if voice::usable_thought(&t.thought, kind) {
                s.push(format!("You're thinking: {}", t.thought));
            }
            if voice::usable_thought(&t.hold_back, kind) {
                s.push(format!("You won't admit: {}", t.hold_back));
            }
        }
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
            (Some(a), _) => s.push(format!("You do remember this: {a}. Say it.")),
            (_, Some(false)) => s.push("They never told you this. Say so. Don't guess and don't hint that you half know.".into()),
            _ => {}
        }
        s.retain(|x| !x.is_empty());
        s.join("\n")
    }

    /// Type a few different replies and send none of them. The first thing that comes to
    /// mind is the stiff one. Seeing it written down next to two others is what shows it.
    fn draft(&self, history: &[Msg], notes: &str, duty: &Duty) -> Result<Vec<String>> {
        let ways = match duty.kind {
            _ if duty.careful() => return Ok(vec![]),
            Some(Kind::Sad) => {
                "one very short and plain, one that asks about the thing that happened, one that offers something to do together now"
            }
            Some(Kind::Science | Kind::Advice) => {
                "one with an everyday picture in it, one that starts with the surprising part, one as short as it can be"
            }
            _ => "one quick and sharp, one where a feeling slips out, one from an angle they won't see coming",
        };
        let n = format!(
            "{}\nDon't send anything yet. Type three replies you might send, one per line, each starting with \"- \". Make them really different: {ways}.",
            with_echoes(notes, duty)
        );
        let ask = Ask { messages: think::with_notes(history, &n, "DRAFT"), temperature: 0.95, max_tokens: 200, schema: None };
        let mut raw = String::new();
        self.model.chat(&ask, &mut |t| {
            raw.push_str(t);
            raw.lines().filter(|l| !l.trim().is_empty()).count() < 4
        })?;
        let lines = raw.lines().filter_map(|l| l.trim().strip_prefix("- ")).map(voice::clean);
        Ok(lines.filter(|l| voice::faults(l, duty).is_empty() && voice::blemishes(l, true, duty).is_empty()).take(3).collect())
    }

    /// Draft, check, redraft. Sentences go out as soon as they pass, except where the whole
    /// reply has to be right before any of it is shown.
    fn speak(&mut self, history: &[Msg], notes: &str, drafts: &[String], duty: &Duty, on: &mut dyn FnMut(Event)) -> Result<String> {
        let mut avoid: Vec<String> = Vec::new();
        let mut best: Option<(usize, String)> = None;
        for attempt in 0..4 {
            // Seeing the same examples again is how she'd copy them again.
            let copied = avoid.iter().any(|a| a.contains("example"));
            let mut n = if copied { notes.to_string() } else { with_echoes(notes, duty) };
            if !drafts.is_empty() && attempt < 2 {
                let l: Vec<_> = drafts.iter().map(|d| format!("- {d}")).collect();
                n.push_str(&format!(
                    "\nYou typed these and haven't sent them:\n{}\nSend the one that sounds most alive and most like you. Fix it if it's stiff. Just that one, not all of them.",
                    l.join("\n")
                ));
            }
            if duty.nickname {
                n.push_str("\nThey called you by a silly name. Object to it.");
            }
            let used: Vec<String> = duty.said.iter().rev().take(5).map(|r| format!("\"{}\"", voice::opening(r))).collect();
            if !used.is_empty() {
                n.push_str(&format!("\nYour last replies opened with {}. Open differently.", used.join(", ")));
            }
            if !avoid.is_empty() {
                n.push_str(&format!("\nYour last draft was wrong: {}. Write a different one.", avoid.join("; ")));
            }
            let ask = Ask {
                messages: think::with_notes(history, &n, "SPEAK"),
                temperature: 0.85 + 0.05 * f64::from(attempt),
                max_tokens: 160,
                schema: None,
            };
            let (mut buf, mut kept, mut bad) = (String::new(), Vec::<String>::new(), Vec::<String>::new());
            let mut rejected: Vec<String> = Vec::new();
            let careful = duty.careful();
            {
                let mut take = |raw: &str, kept: &mut Vec<String>| -> bool {
                    let s = voice::clean(raw);
                    if s.is_empty() || kept.len() >= 3 {
                        return s.is_empty();
                    }
                    let mut f = voice::faults(&s, duty);
                    // Three replies in a row that end by asking something is an interview.
                    if !kept.is_empty() && s.ends_with('?') && voice::too_many_questions(duty) {
                        return true;
                    }
                    // Style is worth two redrafts, not silence.
                    if attempt < 2 {
                        f.extend(voice::blemishes(&s, kept.is_empty(), duty));
                    }
                    if f.is_empty() {
                        if !careful {
                            on(Event::Say(s.clone()));
                        }
                        kept.push(s);
                        true
                    } else {
                        rejected.push(s);
                        bad.extend(f);
                        // A bad first sentence spoils the draft. A later one is just left out.
                        !kept.is_empty()
                    }
                };
                self.model.chat(&ask, &mut |piece| {
                    buf.push_str(piece);
                    // Her private notes are starting to come out. Stop at the first character.
                    if kept.is_empty() && buf.trim_start().starts_with(['[', '{']) || buf.trim_start().starts_with("kind:") {
                        buf.clear();
                        return false;
                    }
                    while let Some(end) = voice::sentence_end(&buf) {
                        let s: String = buf.drain(..end).collect();
                        if !take(&s, &mut kept) {
                            buf.clear();
                            return false;
                        }
                    }
                    true
                })?;
                if !buf.trim().is_empty() {
                    take(&buf.clone(), &mut kept);
                }
            }
            let reply = kept.join(" ");
            bad.dedup();
            let whole = voice::whole_faults(&reply, duty);
            if whole.is_empty() || (!careful && !reply.is_empty()) {
                if careful {
                    on(Event::Say(reply.clone()));
                }
                return Ok(reply);
            }
            self.redrafts += 1;
            if std::env::var_os("AMADEUS_DEBUG").is_some() {
                eprintln!("redraft {attempt}: {bad:?} {whole:?} | kept: {reply} | rejected: {rejected:?}");
            }
            if !reply.is_empty() && best.as_ref().is_none_or(|b| whole.len() < b.0) {
                best = Some((whole.len(), reply));
            }
            avoid = whole.into_iter().filter(|w| w != "say something").chain(bad).take(4).collect();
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
        sleep::sleep(&*self.model, &mut self.store, &who, now, tell)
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
    if let Some(a) = &d.answer {
        return format!("{}. That's what I have.", a.trim_end_matches('.'));
    }
    best.unwrap_or_else(|| "...Give me a second. I had a reply and it was terrible.".into())
}

fn window_start(last: i64) -> i64 {
    (last - VERBATIM).max(0) / BLOCK * BLOCK
}

fn about_time(text: &str) -> bool {
    let re = regex::Regex::new(
        r"(?i)\b(time|date|day|today|tonight|tomorrow|yesterday|morning|evening|night|late|early|week\w*|month|year|hours?|o'clock)\b",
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
