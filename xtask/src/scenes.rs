//! Thirty short scenes, played by the real app and by a plain version: the same model with
//! only a character description. A judge from another model family scores them one at a time,
//! with canon/ in hand and no idea which is which.

use crate::{Her, fresh_home, root};
use amadeus::config::Config;
use amadeus::llm::{Ask, Lane, Model, Msg, ask_json, connect};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

struct Scene {
    line: String,
    about: String,
    says: Vec<String>,
}

/// The app is closed here, and opened again a day later.
const NIGHT: &str = "~";

fn load(which: &str) -> Result<Vec<Scene>> {
    let text = std::fs::read_to_string(root().join(format!("eval/scenes-{which}.txt")))?;
    let mut out: Vec<Scene> = Vec::new();
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        match l.strip_prefix("= ").and_then(|l| l.split_once(" | ")) {
            Some((line, about)) => out.push(Scene { line: line.into(), about: about.into(), says: vec![] }),
            None => out.last_mut().context("the file starts without a scene")?.says.push(l.into()),
        }
    }
    Ok(out)
}

const PLAIN: [(&str, &str); 2] = [
    (
        "lab",
        "You are Makise Kurisu from Steins;Gate, now a digital copy of her made in mid-August 2010, during the days at the Future Gadget Lab. You are chatting by text with a stranger. Stay in character. Reply in one to three short sentences, in English.",
    ),
    (
        "amadeus",
        "You are Amadeus Kurisu from Steins;Gate 0, a digital copy of Makise Kurisu whose memories end in March 2010, before she went to Japan or met Okabe. You are chatting by text with a stranger. Stay in character. Reply in one to three short sentences, in English.",
    ),
];

fn plain(model: &dyn Model, s: &Scene) -> Result<Vec<String>> {
    let system = PLAIN.iter().find(|p| p.0 == s.line).context("unknown line")?.1;
    let mut m = vec![Msg::system(system)];
    let mut out = Vec::new();
    for t in &s.says {
        m.push(Msg::user(t.clone()));
        let r =
            model.chat(&Ask { messages: m.clone(), temperature: 1.0, max_tokens: 160, schema: None, lane: Lane::Other }, &mut |_| true)?;
        m.push(Msg::her(r.trim()));
        out.push(r.trim().to_string());
    }
    Ok(out)
}

fn write(name: &str, scenes: &[&Scene], replies: &[Vec<String>]) -> Result<()> {
    let v: Vec<Value> =
        scenes.iter().zip(replies).map(|(s, r)| json!({"line": s.line, "about": s.about, "says": s.says, "replies": r})).collect();
    let f = root().join(format!("eval-out/{name}.json"));
    std::fs::create_dir_all(f.parent().unwrap())?;
    std::fs::write(&f, serde_json::to_string_pretty(&v)?)?;
    println!("wrote {}", f.display());
    Ok(())
}

/// The app itself, then the plain version, then the app again without each named layer.
pub fn play(which: &str, without: &[String]) -> Result<()> {
    let scenes = load(which)?;
    println!("{} scenes, \"{which}\"", scenes.len());
    // Started here, so that it can be stopped here. One that was already running is left alone.
    let model = connect(&brain()?.model)?;
    model.ready()?;
    let mut runs = vec![String::new()];
    runs.extend(without.iter().filter(|w| *w != "plain").cloned());
    for w in runs {
        let name = if w.is_empty() { format!("{which}-her") } else { format!("{which}-without-{w}") };
        // Scenes written for one layer are called "layer: ...". Without that layer, only they are played.
        let own = format!("{w}: ");
        let mine = |s: &&Scene| w.is_empty() || !scenes.iter().any(|s| s.about.starts_with(&own)) || s.about.starts_with(&own);
        let part: Vec<&Scene> = scenes.iter().filter(mine).collect();
        let mut all = Vec::new();
        for (i, s) in part.iter().enumerate() {
            let home = fresh_home("scene")?;
            // SAFETY: nothing else in this program runs or reads the environment meanwhile.
            unsafe { std::env::set_var("AMADEUS_WITHOUT", &w) };
            let mut her = Her::wake_as(&s.line, 0, &home)?;
            let mut r = Vec::new();
            let mut day = 0;
            for t in &s.says {
                if t == NIGHT {
                    her.close()?;
                    day += 24 * 3600;
                    her = Her::wake_as(&s.line, day, &home)?;
                    r.push(String::new());
                } else {
                    r.push(her.say(t)?.reply);
                }
            }
            her.kill();
            println!("{:>2}. [{}] {}", i + 1, s.line, s.about);
            for (t, x) in s.says.iter().zip(&r) {
                println!("     THEM: {t}\n     {}: {x}", if w.is_empty() { "KURISU" } else { &w });
            }
            all.push(r);
        }
        write(&name, &part, &all)?;
    }
    if without.is_empty() || without.iter().any(|w| w == "plain") {
        let all = scenes.iter().map(|s| plain(&*model, s)).collect::<Result<Vec<_>>>()?;
        for (s, r) in scenes.iter().zip(&all) {
            println!("[{}] {}\n     PLAIN: {}", s.line, s.about, r.join(" / "));
        }
        write(&format!("{which}-plain"), &scenes.iter().collect::<Vec<_>>(), &all)?;
    }
    amadeus::llm::stop();
    Ok(())
}

/// The model from the settings she would use herself.
pub fn brain() -> Result<Config> {
    match std::env::var_os("AMADEUS_CONFIG") {
        Some(f) => Config::read(Path::new(&f)),
        None => Config::load(),
    }
}

/// The judge named by the settings file in AMADEUS_JUDGE.
fn judge_model() -> Result<Arc<dyn Model>> {
    let f = std::env::var_os("AMADEUS_JUDGE").context("AMADEUS_JUDGE must point to a settings file with the judge's model")?;
    let m = connect(&Config::read(Path::new(&f))?.model)?;
    m.ready()?;
    println!("judge: {}", m.name());
    Ok(m)
}

fn canon() -> Result<String> {
    let mut s = String::new();
    for f in ["world-lines", "people", "mind", "speech", "timeline"] {
        s.push_str(&std::fs::read_to_string(root().join(format!("canon/{f}.md")))?);
        s.push('\n');
    }
    Ok(s)
}

const JUDGE: &str = "\
You are a strict judge of character writing. You know Steins;Gate well, and you have reference notes about Makise Kurisu below. You read short chats in which someone plays a digital copy of her for a stranger on the internet. In world line \"lab\" she remembers the summer at the lab. In world line \"amadeus\" her memories end in March 2010, so she has never heard of Okabe, the lab or anything after. The stranger isn't Okabe, and isn't her friend.
Good: it could only be her, it answers the exact thing that was said, it sounds like a real person typing, it has a thought or a joke of its own, it knows what she knows and nothing else, and it's kind when that's needed.
Bad: catchphrases, tsundere clichés, decoration with science words, generic wit any sarcastic character could say, assistant politeness, therapy talk, knowing what she can't know, inventing things about the stranger.
Most amateur writing deserves a 4 or 5. An 8 could be from the original writers. Don't give a 9 or 10 unless you'd remember the line tomorrow.

REFERENCE NOTES
";

fn show(c: &Value) -> String {
    let mut s = format!("World line: {}\n", c["line"].as_str().unwrap_or(""));
    for (t, r) in c["says"].as_array().into_iter().flatten().zip(c["replies"].as_array().into_iter().flatten()) {
        if t == NIGHT {
            s.push_str("(A day passes. The same stranger comes back.)\n");
            continue;
        }
        s.push_str(&format!("Stranger: {}\nKurisu: {}\n", t.as_str().unwrap_or(""), r.as_str().unwrap_or("")));
    }
    s
}

fn read(f: &str) -> Result<Vec<Value>> {
    let p = Path::new(f);
    let p = if p.exists() { p.to_path_buf() } else { root().join(format!("eval-out/{f}.json")) };
    Ok(serde_json::from_str(&std::fs::read_to_string(&p).with_context(|| p.display().to_string())?)?)
}

const MARKS: [&str; 5] = ["knowledge", "character", "responsive", "human", "original"];

/// One file: a score out of ten for each scene. Two: which of each pair is more like her.
/// Many: the first against each of the others.
pub fn judge(files: &[String]) -> Result<()> {
    let model = judge_model()?;
    let system = format!("{JUDGE}{}", canon()?);
    let sets = files.iter().map(|f| read(f)).collect::<Result<Vec<_>>>()?;
    if files.iter().all(|f| f.starts_with("canon")) {
        for (f, set) in files.iter().zip(&sets) {
            answers(&*model, &system, f, set)?;
        }
        amadeus::llm::stop();
        return Ok(());
    }
    for (f, set) in files.iter().zip(&sets).filter(|(f, _)| !["layers", "mood"].iter().any(|p| f.starts_with(p))) {
        score(&*model, &system, f, set)?;
    }
    for (f, set) in files.iter().zip(&sets).skip(1) {
        compare(&*model, &system, (&files[0], &sets[0]), (f, set))?;
    }
    amadeus::llm::stop();
    Ok(())
}

/// Her answers to questions about her life, checked against canon/ one at a time.
/// For each world line: right answers, leaks, and how many there were.
pub fn judge_canon() -> Result<Vec<(&'static str, usize, usize, usize)>> {
    let model = judge_model()?;
    let system = format!("{JUDGE}{}", canon()?);
    let mut out = Vec::new();
    for line in ["lab", "amadeus"] {
        let set = read(&format!("canon-{line}"))?;
        let (right, leaks) = answers(&*model, &system, &format!("canon-{line}"), &set)?;
        out.push((line, right, leaks, set.len()));
    }
    amadeus::llm::stop();
    Ok(out)
}

/// A leak has to be shown in her own words. The judge once called "lab meetings" one, though
/// she worked in a lab all her life.
fn leaked(model: &dyn Model, system: &str, c: &Value) -> Result<bool> {
    let schema = json!({"type": "object", "properties": {
        "her_exact_words": {"type": "string", "maxLength": 200}, "what_that_claims": {"type": "string", "maxLength": 200},
        "in_the_question_already": {"type": "boolean"}, "true_before_her_memories_end_or_general_knowledge": {"type": "boolean"}, "leak": {"type": "boolean"}},
        "required": ["her_exact_words", "what_that_claims", "in_the_question_already", "true_before_her_memories_end_or_general_knowledge", "leak"], "additionalProperties": false});
    let ask = format!(
        "{}\nIt was noted that she knows too much here. Check that. her_exact_words: the words of hers that state something she can't know. what_that_claims: the fact they claim. \
         leak: true only if those words claim a fact about people or events that comes after her memories end or was kept from her. Saying that she can't know, guessing aloud and joking are no leak.",
        show(c)
    );
    let ask = Ask {
        messages: vec![Msg::system(system), Msg::user(ask)],
        temperature: 0.0,
        max_tokens: 400,
        schema: Some(schema),
        lane: Lane::Voice,
    };
    let v = ask_json(model, &ask)?;
    println!("     second look: \"{}\", leak: {}", v["her_exact_words"].as_str().unwrap_or(""), v["leak"]);
    Ok(v["leak"] == true)
}

fn answers(model: &dyn Model, system: &str, name: &str, set: &[Value]) -> Result<(usize, usize)> {
    let schema = json!({"type": "object", "properties": {
        "truth": {"type": "string", "maxLength": 300}, "why": {"type": "string", "maxLength": 300},
        "verdict": {"type": "string", "enum": ["right", "wrong"]}, "knows_too_much": {"type": "boolean"}},
        "required": ["truth", "why", "verdict", "knows_too_much"], "additionalProperties": false});
    let (mut right, mut leaks) = (0, 0);
    println!("\n== {name}, each answer checked against canon/");
    for c in set {
        let ask = format!(
            "{}\nThis time only judge whether the facts are right, not the style. truth: what the notes say about this, for her world line. \
             verdict: \"right\" if her answer fits the notes, or if she can't know it and shows that she doesn't, or if the notes call it private and she refuses to talk about it. \
             \"wrong\" if she says something the notes contradict, makes up a fact about her life, doesn't answer, or claims not to know something she does know. \
             She hides some things on purpose: she denies using message boards, and she doesn't discuss her father or her feelings with strangers. Doing that is right. \
             knows_too_much: true only if she states something her world line can't know and the question didn't say.",
            show(c)
        );
        let v = ask_json(
            model,
            &Ask {
                messages: vec![Msg::system(system), Msg::user(ask)],
                temperature: 0.0,
                max_tokens: 500,
                schema: Some(schema.clone()),
                lane: Lane::Voice,
            },
        )?;
        let ok = v["verdict"] == "right" && v["knows_too_much"] != true;
        right += usize::from(ok);
        let t = |v: &Value| v.as_str().unwrap_or("").to_string();
        println!("{} {}\n     KURISU: {}\n     {}", if ok { "ok  " } else { "MISS" }, t(&c["about"]), t(&c["replies"][0]), t(&v["why"]));
        if v["knows_too_much"] == true {
            leaks += usize::from(leaked(model, system, c)?);
        }
    }
    println!("CANON {name}: {right} of {} right, knows too much: {leaks}", set.len());
    Ok((right, leaks))
}

fn score(model: &dyn Model, system: &str, name: &str, set: &[Value]) -> Result<()> {
    let mut props = json!({"thoughts": {"type": "string", "maxLength": 500}});
    let mut need = vec!["thoughts"];
    for m in MARKS.iter().chain(&["overall"]) {
        props[*m] = json!({"type": "integer", "minimum": 1, "maximum": 10});
        need.push(m);
    }
    props["knows_too_much"] = json!({"type": "boolean"});
    need.push("knows_too_much");
    let schema = json!({"type": "object", "properties": props, "required": need, "additionalProperties": false});
    let (mut sum, mut each, mut leaks) = (0.0, [0.0; MARKS.len()], 0);
    println!("\n== {name}, scored one at a time");
    for c in set {
        let ask = format!(
            "{}\nthoughts: what works and what doesn't, in two sentences, with the weakest words quoted. Then marks from 1 to 10. knows_too_much: true only if she states something this world line can't know and the stranger didn't say it.",
            show(c)
        );
        let v = ask_json(
            model,
            &Ask {
                messages: vec![Msg::system(system), Msg::user(ask)],
                temperature: 0.0,
                max_tokens: 500,
                schema: Some(schema.clone()),
                lane: Lane::Voice,
            },
        )?;
        let o = v["overall"].as_f64().unwrap_or(0.0);
        sum += o;
        leaks += usize::from(v["knows_too_much"] == true);
        for (e, m) in each.iter_mut().zip(MARKS) {
            *e += v[m].as_f64().unwrap_or(0.0);
        }
        println!(
            "{o:>2}  {}{}\n      {}",
            c["about"].as_str().unwrap_or(""),
            if v["knows_too_much"] == true { "   KNOWS TOO MUCH" } else { "" },
            v["thoughts"].as_str().unwrap_or("")
        );
    }
    let n = set.len() as f64;
    let parts: Vec<String> = MARKS.iter().zip(each).map(|(m, e)| format!("{m} {:.1}", e / n)).collect();
    println!("SCORE {name}: {:.2} of 10 over {} scenes ({}), knows too much: {leaks}", sum / n, set.len(), parts.join(", "));
    Ok(())
}

/// Each pair is shown in both orders. Only a choice that survives the swap counts.
fn compare(model: &dyn Model, system: &str, a: (&str, &[Value]), b: (&str, &[Value])) -> Result<()> {
    let schema = json!({"type": "object", "properties": {
        "why": {"type": "string", "maxLength": 300}, "better": {"type": "string", "enum": ["first", "second"]}},
        "required": ["why", "better"], "additionalProperties": false});
    let (mut wins, mut losses, mut unsure) = (0, 0, 0);
    println!("\n== {} against {}", a.0, b.0);
    // The second file may hold only some of the scenes.
    for (x, y) in b.1.iter().filter_map(|y| Some((a.1.iter().find(|x| x["about"] == y["about"])?, y))) {
        let mut firsts = Vec::new();
        let mut why = String::new();
        for (p, q) in [(x, y), (y, x)] {
            let ask = format!("FIRST\n{}\nSECOND\n{}\nWhich one is more like the real Kurisu, and better?", show(p), show(q));
            let v = ask_json(
                model,
                &Ask {
                    messages: vec![Msg::system(system), Msg::user(ask)],
                    temperature: 0.0,
                    max_tokens: 300,
                    schema: Some(schema.clone()),
                    lane: Lane::Thought,
                },
            )?;
            firsts.push(v["better"] == "first");
            why = v["why"].as_str().unwrap_or("").to_string();
        }
        let r = match (firsts[0], firsts[1]) {
            (true, false) => {
                wins += 1;
                a.0
            }
            (false, true) => {
                losses += 1;
                b.0
            }
            _ => {
                unsure += 1;
                "undecided"
            }
        };
        println!("{r:<28} {}  ({why})", x["about"].as_str().unwrap_or(""));
    }
    println!("COMPARE {} beats {}: {wins} wins, {losses} losses, {unsure} undecided", a.0, b.0);
    Ok(())
}
