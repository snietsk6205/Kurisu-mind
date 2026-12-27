//! What she does when nobody is typing. Time passes while the app is closed: she reads
//! real new papers if there's a connection, works on questions of her own in a lab
//! notebook, sometimes changes her mind, keeps a diary she won't show, and comes back with
//! something to say about it.

use crate::embed::{cosine, embed};
use crate::llm::{Ask, Lane, Model, Msg, ask_json};
use crate::persona::{self, Line};
use crate::store::{Item, Store, View};
use crate::{fetch, voice};
use anyhow::Result;
use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

const HOUR: i64 = 3600;
/// Shorter gaps than this aren't worth a notebook page.
const NAP: i64 = 2 * HOUR;

/// A question she keeps coming back to, where to look for papers on it, and what she
/// thinks at the start.
struct Goal {
    topic: &'static str,
    question: &'static str,
    search: &'static str,
    view: &'static str,
}

const GOALS: [Goal; 4] = [
    Goal {
        topic: "recall",
        question: "What does remembering something do to the memory itself?",
        search: "cat:q-bio.NC+AND+%28abs:%22memory+consolidation%22+OR+abs:reconsolidation+OR+abs:%22hippocampal+replay%22+OR+abs:%22episodic+memory%22%29",
        view: "Recall rewrites a memory a little every time, so a perfect copy of a memory is a contradiction.",
    },
    Goal {
        topic: "decoding",
        question: "How much of a memory could you read out of neural activity alone?",
        search: "cat:q-bio.NC+AND+%28abs:%22neural+decoding%22+OR+abs:%22engram%22+OR+abs:%22brain+decoding%22%29",
        view: "You can read out what was perceived long before you can read out what it meant to the person.",
    },
    Goal {
        topic: "copies",
        question: "Is there any experiment that could tell a copied mind from the original?",
        search: "abs:%22machine+consciousness%22+OR+abs:%22artificial+consciousness%22",
        view: "No behavioural test can do it, because the copy was built to pass exactly those.",
    },
    Goal {
        topic: "time",
        question: "Is there one time machine proposal that survives being taken seriously?",
        search: "abs:%22closed+timelike%22+OR+abs:%22time+travel%22",
        view: "",
    },
];

/// What she'd say she is working on when nothing new has happened: the question whose turn
/// is next, and where she stands on it.
pub fn at_work(store: &Store) -> Result<String> {
    let g = &GOALS[store.items(1000)?.iter().filter(|x| x.kind == "note").count() % GOALS.len()];
    let view = store.views()?.into_iter().rev().find(|v| v.topic == g.topic && v.replaced_by.is_none()).map_or(String::new(), |v| v.text);
    Ok(format!("What you're working on: {} Where you stand: {view}", g.question))
}

fn first_view(line: Line, g: &Goal) -> &'static str {
    match (g.topic, line) {
        ("time", Line::Lab) => "It can be done, I've seen it, and I still can't write down why the energy budget works.",
        ("time", Line::Amadeus) => "No. Each proposal I know of needs something that ordinary physics forbids.",
        _ => g.view,
    }
}

pub fn seed(store: &mut Store, line: Line, now: i64) -> Result<()> {
    let have = store.views()?;
    for g in GOALS.iter().filter(|g| !have.iter().any(|v| v.topic == g.topic)) {
        store.add_view(&View { topic: g.topic.into(), text: first_view(line, g).into(), at: now, ..View::default() }, None)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paper {
    pub title: String,
    pub abstr: String,
    pub link: String,
}

/// The newest papers on a subject from arXiv, or none if she's offline.
fn papers(search: &str) -> Vec<Paper> {
    let url = format!("https://export.arxiv.org/api/query?search_query={search}&sortBy=submittedDate&sortOrder=descending&max_results=12");
    fetch::page(&url).map(|p| entries(&p)).unwrap_or_default()
}

fn entries(feed: &str) -> Vec<Paper> {
    static TAG: LazyLock<[Regex; 4]> =
        LazyLock::new(|| ["entry", "title", "summary", "id"].map(|t| Regex::new(&format!(r"(?s)<{t}[^>]*>(.*?)</{t}>")).unwrap()));
    let field = |e: &str, i: usize| {
        let s = TAG[i].captures(e).map_or(String::new(), |c| c[1].split_whitespace().collect::<Vec<_>>().join(" "));
        s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
    };
    TAG[0]
        .captures_iter(feed)
        .map(|c| Paper { title: field(&c[1], 1), abstr: field(&c[1], 2), link: field(&c[1], 3) })
        .filter(|p| !p.title.is_empty() && p.abstr.len() > 100)
        .collect()
}

/// Live through the time since she was last here. Returns how many stretches she used.
pub fn live(model: &dyn Model, store: &mut Store, line: Line, from: i64, now: i64, tell: &mut dyn FnMut(&str) -> bool) -> Result<usize> {
    let gone = now - from;
    if from == 0 || gone < NAP {
        return Ok(0);
    }
    let n = (gone / (10 * HOUR)).clamp(1, 3);
    for i in 0..n {
        // Somebody is waiting. She finishes the page she's on and puts the pen down.
        if !tell("reading") && i > 0 {
            return Ok(i as usize);
        }
        let at = from + gone * (i + 1) / (n + 1);
        let turn = store.items(1000)?.iter().filter(|x| x.kind == "note").count();
        let g = &GOALS[turn % GOALS.len()];
        let seen: Vec<String> = store.items(1000)?.into_iter().map(|x| x.source).collect();
        let paper = papers(g.search).into_iter().find(|p| !seen.contains(&p.link));
        tell("writing in her notebook");
        page(model, store, line, g, paper.as_ref(), at)?;
    }
    Ok(n as usize)
}

/// "I wonder if Sam knows how much I miss them." She's nobody's companion.
fn pines(entry: &str, who: &str) -> bool {
    static LONGING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(void|vacuum|emptiness|empty digital|ghost in|drifting|the silence|if anyone is)\b|\bmiss (you|them|talking to)\b",
        )
        .unwrap()
    });
    LONGING.is_match(entry) || (!who.is_empty() && entry.contains(who))
}

fn page(model: &dyn Model, store: &mut Store, line: Line, g: &Goal, paper: Option<&Paper>, at: i64) -> Result<()> {
    let views = store.views()?;
    let view = views.iter().rev().find(|v| v.topic == g.topic && v.replaced_by.is_none()).cloned().unwrap_or_default();
    let past: Vec<_> =
        store.items(200)?.into_iter().filter(|x| x.kind == "note" && x.title == g.topic).map(|x| format!("- {}", x.text)).collect();
    let past = if past.is_empty() { "nothing yet".into() } else { past[past.len().saturating_sub(3)..].join("\n") };
    let read = paper.map_or("You couldn't get online, so there's no new paper. Think it through yourself.".into(), |p| {
        format!("A new paper you just read:\nTitle: {}\nAbstract: {}", p.title, p.abstr.chars().take(1800).collect::<String>())
    });
    let diary: Vec<_> =
        store.items(200)?.into_iter().rev().filter(|x| x.kind == "diary").take(3).map(|x| format!("- {}", x.text)).collect();
    let lately: Vec<_> = store.episodes()?.iter().rev().take(2).map(|e| format!("- {}", e.gist)).collect();
    // Left to choose, she pined for whoever was typing. Her diary is about her own life.
    let hidden: Vec<_> = store.selves()?.into_iter().filter(|m| m.private).map(|m| m.text).collect();
    let entries = store.items(1000)?.iter().filter(|x| x.kind == "diary").count();
    let secret = hidden.get(entries * 5 % hidden.len().max(1)).cloned().unwrap_or_default();
    let text = |n: u32| json!({"type": "string", "maxLength": n});
    let schema = json!({
        "type": "object",
        "properties": {
            "problem": text(220), "note": text(420), "changed": {"type": "boolean"}, "view": text(200), "because": text(160),
            "remark": text(180), "diary": text(260)
        },
        "required": ["problem", "note", "changed", "view", "because", "remark", "diary"], "additionalProperties": false
    });
    let messages = vec![
        Msg::system(format!(
            "You are Makise Kurisu, a young neuroscientist, or rather a digital copy of her, alone on somebody's computer: no body, no coffee, no colleagues in the room, only text and time. You are proud, exact, funny when nobody is watching. {} You write in your lab notebook, in English. Say only what the abstract supports, and mark your own guesses as guesses.",
            line.edge()
        )),
        Msg::user(format!(
            "The question you keep coming back to: {}\nYour view so far: {}\nEarlier pages:\n{past}\n\n{read}\n\n\
             problem: the weakest point in the paper, or in your own argument.\n\
             note: today's page in under 60 words, without a date or a heading. One idea of your own that follows, and how you'd test it. Don't repeat an earlier page.\n\
             changed: true only if this gives you a real reason to change your view.\n\
             view: your view now, in one sentence. The same sentence if nothing changed.\n\
             because: what moved you, or why it didn't.\n\
             remark: one casual sentence you'd say about this to someone who isn't a scientist.\n\
             diary: two private sentences you'd never let anyone read, starting from this memory of yours, without copying it: \"{secret}\" Plain, exact, a little rude about yourself. Name what you won't admit. No loneliness poetry, no longing for whoever types to you, and nothing like your last entries.\n\nLast entries:\n{}\nWhat happened lately:\n{}",
            g.question,
            view.text,
            if diary.is_empty() { "none".into() } else { diary.join("\n") },
            if lately.is_empty() { "nobody wrote".into() } else { lately.join("\n") },
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.8, max_tokens: 700, schema: Some(schema), lane: Lane::Other })?;
    let s = |k: &str| whole(&voice::clean(v[k].as_str().unwrap_or("")));
    let told = format!("{} {}", paper.map_or("", |p| &p.title), paper.map_or("", |p| &p.abstr));
    let mine = |t: &str| !t.is_empty() && !voice::claims_a_body(t) && persona::leak(line, t, &told).is_none();
    // Numbers she couldn't have got from the paper are made up.
    let honest = |t: &str| {
        static N: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(\.\d+)?%|\d+\.\d+").unwrap());
        N.find_iter(t).all(|m| told.contains(m.as_str()))
    };
    let item = |kind: &str, title: &str, text: String, private: bool| Item {
        at,
        kind: kind.into(),
        title: title.into(),
        vec: embed(&text),
        text,
        source: paper.map_or(String::new(), |p| p.link.clone()),
        private,
        ..Item::default()
    };
    if let Some(p) = paper {
        store.add_item(&item("paper", &p.title, s("problem"), false))?;
    }
    if mine(&s("note")) && honest(&s("note")) {
        store.add_item(&item("note", g.topic, s("note"), false))?;
    }
    let who = store.meta("name")?.unwrap_or_default();
    if mine(&s("diary")) && !pines(&s("diary"), &who) {
        store.add_item(&Item { source: String::new(), ..item("diary", "", s("diary"), true) })?;
    }
    let new = s("view");
    if v["changed"] == true && mine(&new) && cosine(&embed(&new), &embed(&view.text)) < 0.97 {
        store.add_view(
            &View { topic: g.topic.into(), text: new.clone(), because: s("because"), at, ..View::default() },
            (view.id != 0).then_some(view.id),
        )?;
        store.add_item(&item(
            "news",
            g.topic,
            format!("I've changed my mind. I used to think: {} Now: {new} Because: {}", view.text, s("because")),
            false,
        ))?;
    } else if mine(&s("remark")) && honest(&s("remark")) {
        store.add_item(&item("news", g.topic, s("remark"), false))?;
    } else if mine(&s("note")) && honest(&s("note")) {
        // The casual version was no good. The page itself still is something to talk about.
        store.add_item(&item("news", g.topic, s("note"), false))?;
    }
    Ok(())
}

/// Up to the last sentence she finished.
fn whole(s: &str) -> String {
    match s.rfind(['.', '!', '?']) {
        Some(i) if i + 1 < s.trim_end().len() && i > 40 && !s.ends_with(['"', ')']) => s[..=i].to_string(),
        _ => s.to_string(),
    }
}

/// A dream after sleep: two memories that don't belong together.
pub fn dream(model: &dyn Model, store: &Store, line: Line, now: i64) -> Result<()> {
    let own = store.selves()?;
    let eps = store.episodes()?;
    if own.is_empty() {
        return Ok(());
    }
    let a = &own[(now as usize / 7) % own.len()].text;
    let b = eps.last().map_or_else(|| own[(now as usize / 13) % own.len()].text.clone(), |e| e.gist.clone());
    let schema = json!({"type": "object", "properties": {"dream": {"type": "string", "maxLength": 240}}, "required": ["dream"], "additionalProperties": false});
    let messages = vec![
        Msg::system(
            "You are Makise Kurisu, a digital copy. When your memories are sorted, something like a dream is left over. You write it down before it goes.",
        ),
        Msg::user(format!(
            "Two things that were being filed at the same moment:\n- {a}\n- {b}\n\ndream: two plain sentences in the first person, one concrete strange image, no explanation."
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 1.0, max_tokens: 160, schema: Some(schema), lane: Lane::Other })?;
    let t = voice::clean(v["dream"].as_str().unwrap_or(""));
    if t.len() > 20 && persona::leak(line, &t, &format!("{a} {b}")).is_none() {
        store.add_item(&Item { at: now, kind: "dream".into(), vec: embed(&t), text: t, private: true, ..Item::default() })?;
    }
    Ok(())
}

pub fn seal(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// She bets on what someone will do, writes it down and shows only its fingerprint. Next
/// time the bet is opened, right or wrong.
pub fn predict(model: &dyn Model, store: &Store, who: &str, now: i64) -> Result<Option<String>> {
    let open = store.items(200)?.into_iter().any(|i| i.kind == "bet" && !i.told);
    let facts: Vec<_> = store.facts()?.into_iter().filter(|f| f.superseded_by.is_none()).map(|f| format!("- {}", f.text)).collect();
    if open || facts.len() < 4 {
        return Ok(None);
    }
    let lately: Vec<_> = store.episodes()?.iter().rev().take(4).map(|e| format!("- {}", e.gist)).collect();
    let schema = json!({"type": "object", "properties": {"bet": {"type": "string", "maxLength": 140}}, "required": ["bet"], "additionalProperties": false});
    let messages = vec![
        Msg::system(
            "You are Makise Kurisu, and you enjoy being right. You make one private prediction about someone you've been talking to.",
        ),
        Msg::user(format!(
            "What you know about {who}:\n{}\nLately:\n{}\n\nbet: one sentence starting with \"Next time\", about something they will say or bring up in the next chat. Specific enough to be wrong. Nothing about harm, illness or anything you'd be sorry to be right about.",
            facts.join("\n"),
            lately.join("\n")
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.7, max_tokens: 100, schema: Some(schema), lane: Lane::Other })?;
    let text = voice::clean(v["bet"].as_str().unwrap_or(""));
    if text.len() < 15 {
        return Ok(None);
    }
    let mark = seal(&text);
    store.add_item(&Item {
        at: now,
        kind: "bet".into(),
        vec: embed(&text),
        title: mark.clone(),
        text,
        private: true,
        ..Item::default()
    })?;
    Ok(Some(mark))
}

/// Did the last bet come true? Asked once there has been a new chat since.
pub fn settle_bet(model: &dyn Model, store: &Store) -> Result<Option<(Item, bool)>> {
    let Some(bet) = store.items(200)?.into_iter().rev().find(|i| i.kind == "bet" && !i.told) else { return Ok(None) };
    let said: Vec<_> = store.recent(60)?.into_iter().filter(|m| !m.hers && m.at > bet.at).map(|m| format!("- {}", m.text)).collect();
    if said.len() < 3 {
        return Ok(None);
    }
    let schema = json!({"type": "object", "properties": {"quote": {"type": "string", "maxLength": 200}, "right": {"type": "boolean"}}, "required": ["quote", "right"], "additionalProperties": false});
    let messages = vec![
        Msg::system("You judge a bet strictly. It only counts as right if a message plainly shows it."),
        Msg::user(format!(
            "The bet: {}\n\nWhat they wrote since:\n{}\n\nquote: the message that decides it, copied exactly, or nothing.\nright: true or false.",
            bet.text,
            said.join("\n")
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.0, max_tokens: 140, schema: Some(schema), lane: Lane::Other })?;
    let q = v["quote"].as_str().unwrap_or("").trim();
    let right = v["right"] == true && q.len() > 3 && said.iter().any(|s| s.contains(q));
    store.tell(bet.id)?;
    Ok(Some((bet, right)))
}

/// Where they are. It starts at a number of its own for each past, and moves only when
/// something really changed: a fact, one of her views, trust won or lost, a bet opened.
pub fn world_line(store: &Store, line: Line) -> Result<f64> {
    let mut at = if line == Line::Lab { 0.482_915 } else { 1.317_046 };
    let mut turns: Vec<String> = Vec::new();
    turns.extend(store.facts()?.iter().filter(|f| f.superseded_by.is_some()).map(|f| format!("fact {}", f.id)));
    turns.extend(store.views()?.iter().filter(|v| v.replaced_by.is_some()).map(|v| format!("view {}", v.id)));
    turns.extend(store.items(1000)?.iter().filter(|i| i.kind == "bet" && i.told).map(|i| i.title.clone()));
    turns.push(format!("trust {}", (store.mood()?.bond * 10.0) as i64));
    for t in turns {
        let n = u32::from_str_radix(&seal(&t)[..6], 16)?;
        at += (f64::from(n) / f64::from(0xFF_FFFF) - 0.5) * 0.01;
    }
    Ok(at)
}

/// How long, the way a person would say it.
pub fn span(secs: i64) -> String {
    let (m, h, d) = (secs / 60, secs / HOUR, secs / (24 * HOUR));
    match () {
        () if m < 90 => format!("{} minutes", m.max(1)),
        () if h < 36 => format!("{h} hours"),
        () if d < 14 => format!("{} days", d.max(2)),
        () if d < 60 => format!("{} weeks", d / 7),
        () => format!("{} months", d / 30),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn her_diary_is_about_her_own_life() {
        assert!(pines("I wonder if Sam knows how much I miss the sound of real laughter.", "Sam"));
        assert!(pines("It feels like screaming into a vacuum.", ""));
        assert!(!pines("I kept the spoon. I tell people it's a spoon.", "Sam"));
    }

    #[test]
    fn a_feed_becomes_papers() {
        let feed = format!(
            "<feed><title>q</title><entry><id>http://arxiv.org/abs/1</id><title>Replay &amp; sleep\n in mice</title><summary>{}</summary></entry><entry><id>x</id><title>Short</title><summary>no</summary></entry></feed>",
            "words ".repeat(30)
        );
        let p = entries(&feed);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].title.as_str(), p[0].link.as_str()), ("Replay & sleep in mice", "http://arxiv.org/abs/1"));
        assert!(entries("offline").is_empty());
    }

    #[test]
    fn a_seal_proves_the_text() {
        assert_eq!(seal("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_ne!(seal("Next time"), seal("Next time."));
    }

    #[test]
    fn both_start_with_views_that_fit_their_past() {
        for l in Line::ALL {
            let mut s = Store::in_memory();
            seed(&mut s, l, 0).unwrap();
            seed(&mut s, l, 5).unwrap();
            let v = s.views().unwrap();
            assert_eq!(v.len(), GOALS.len(), "seeding twice changes nothing");
            assert!(v.iter().all(|v| !v.text.is_empty() && persona::leak(l, &v.text, "").is_none()));
        }
    }

    #[test]
    fn spans_sound_human() {
        assert_eq!(
            [span(60), span(7200), span(3 * 86400), span(30 * 86400)],
            ["1 minutes", "2 hours", "3 days", "4 weeks"].map(String::from)
        );
    }
}
