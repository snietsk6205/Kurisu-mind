use amadeus::config::{self, Config};
use amadeus::mind::{Event, Mind};
use amadeus::persona::Line;
use amadeus::store::{Fact, Store};
use amadeus::{ears, embed, life, llm, speech, ui};
use anyhow::{Result, bail};
use serde_json::json;
use std::io::{BufRead, IsTerminal, Write};

const HELP: &str = "\
amadeus            talk to her
amadeus setup      write the settings file and fetch the model
amadeus doctor     check that everything works
amadeus sleep      sort today's chat into long-term memory
amadeus facts      print what she knows about you
amadeus bench      measure speed, memory and graphics memory
amadeus calls off  stop her calling while the app is closed (or on)
amadeus pipe       one message per line in, JSON events out (for scripts and tests)";

fn main() {
    let r = run();
    llm::stop();
    if let Err(e) = r {
        eprintln!("amadeus: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cfg = Config::load()?;
    match std::env::args().nth(1).as_deref() {
        None => {
            if !std::io::stdout().is_terminal() {
                bail!("this needs a terminal. For scripts there's `amadeus pipe`");
            }
            let model = llm::connect(&cfg.model)?;
            if model.ready().is_err() {
                setup(&cfg)?;
            }
            let name = model.name();
            let line = match cfg.line()? {
                Some(l) => l,
                None => choose(&cfg)?,
            };
            let mut mind = Mind::new(Store::open(&cfg.db(line))?, line, model)?;
            mind.drafts = cfg.model.drafts.max(1);
            open(&cfg, mind, name)
        }
        Some("setup") => setup(&cfg),
        Some("doctor") => doctor(&cfg),
        Some("sleep") => {
            let mut m = wake(&cfg)?;
            let r = m.sleep(&mut |s| println!("  {s}"))?;
            println!("{r}");
            Ok(())
        }
        Some("facts") => {
            let all = Store::open(&cfg.db(line_or(&cfg)?))?.facts()?;
            for f in all.iter().filter(|f| f.superseded_by.is_none()) {
                println!("{}", f.text);
                for (t, at) in amadeus::recall::history(&all, f.id) {
                    println!("    until {}: {t}", amadeus::mind::date(at));
                }
            }
            Ok(())
        }
        Some("pipe") => pipe(&cfg),
        Some("call") => call(&cfg),
        Some("calls") => calls(std::env::args().nth(2).as_deref() != Some("off")),
        Some("bench") => bench(&cfg),
        Some("say") => say(),
        Some("hear") => hear(),
        Some("save-loop") => save_loop(&cfg),
        Some("help" | "--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("amadeus {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(x) => bail!("I don't know \"{x}\"\n\n{HELP}"),
    }
}

fn wake(cfg: &Config) -> Result<Mind> {
    let model = llm::connect(&cfg.model)?;
    model.ready()?;
    let line = line_or(cfg)?;
    let mut mind = Mind::new(Store::open(&cfg.db(line))?, line, model)?;
    mind.drafts = cfg.model.drafts.max(1);
    Ok(mind)
}

/// Scripts can't be asked, so without a choice they get the backup.
fn line_or(cfg: &Config) -> Result<Line> {
    Ok(cfg.line()?.unwrap_or(Line::Amadeus))
}

/// Asked once, at the first start.
fn choose(cfg: &Config) -> Result<Line> {
    println!("Which Kurisu? They have separate memories, and this is asked once.\n");
    println!("  1  She lived the summer of 2010 in Akihabara, and remembers it.");
    println!("  2  Amadeus. Her memories stop at a backup made that March.\n");
    loop {
        print!("1 or 2: ");
        std::io::stdout().flush()?;
        let mut s = String::new();
        if std::io::stdin().read_line(&mut s)? == 0 {
            bail!("no world line picked");
        }
        let line = match s.trim() {
            "1" => Line::Lab,
            "2" => Line::Amadeus,
            _ => continue,
        };
        cfg.pick(line)?;
        return Ok(line);
    }
}

fn setup(cfg: &Config) -> Result<()> {
    let p = config::path();
    if !p.exists() {
        std::fs::create_dir_all(p.parent().unwrap())?;
        std::fs::write(&p, config::TEMPLATE)?;
        println!("Settings: {}", p.display());
    }
    let model = llm::connect(&cfg.model)?;
    if let Err(e) = model.ready() {
        if !e.to_string().contains("amadeus setup") {
            return Err(e);
        }
        println!("Fetching {}. This happens once.", model.name());
        let mut last = String::new();
        model.install(&mut |s| {
            if s != last {
                print!("\r\x1b[K  {s}");
                std::io::stdout().flush().ok();
                last = s.to_string();
            }
        })?;
        println!();
        model.ready()?;
    }
    println!("Ready: {}", model.name());
    if cfg.voice.enabled {
        println!("Fetching her voice and hearing, about 1.7 GB, once.");
        speech::install(&speech::folder())?;
        ears::install(&cfg.voice.ears)?;
        println!("Ready: voice \"{}\"", cfg.voice.name);
    }
    if cfg.calls && calls(true).is_err() {
        println!("She can't call while the app is closed, because this system has no systemd for your user.");
    }
    Ok(())
}

/// Start the app, with what the boot sequence may truthfully say.
fn open(cfg: &Config, mind: Mind, model: String) -> Result<()> {
    let now = mind.now();
    let (m, f, e) = mind.store.counts()?;
    let since = |k: &str| -> Result<Option<i64>> { Ok(mind.store.meta(k)?.and_then(|s| s.parse::<i64>().ok()).filter(|t| *t > 0)) };
    let voice = cfg.voice.enabled && speech::installed(&speech::folder());
    let checks = vec![
        format!("memory {}", if mind.store.healthy()? { "intact" } else { "DAMAGED" }),
        format!("{m} messages   {f} facts   {e} episodes"),
        since("alive")?.map_or("first contact".into(), |t| format!("last signal {} ago", life::span(now - t))),
        match mind.line {
            Line::Lab => "memories end in August 2010".into(),
            Line::Amadeus => "memories end in March 2010".into(),
        },
        if voice { "voice ready".into() } else { "no voice, text only".into() },
    ];
    let name = model.rsplit('/').next().unwrap_or(&model).trim_end_matches(".gguf").to_string();
    // A call that came while the app was closed can still be answered for a while.
    let ring = since("ringing")?.is_some_and(|t| now - t < 15 * 60);
    mind.store.set_meta("ringing", "0")?;
    let o = ui::Options {
        auto_sleep: cfg.auto_sleep,
        calls: cfg.calls,
        voice: voice.then(|| cfg.voice.name.clone()),
        threads: cfg.voice.threads,
        language: (!cfg.voice.language.is_empty()).then(|| cfg.voice.language.clone()),
        ears: ears::file(&cfg.voice.ears),
    };
    ui::run(mind, ui::Facts { model: name, line: cfg.line()?.unwrap_or(Line::Amadeus), checks }, o, ring)
}

/// Run by a timer while the app is closed. No model is loaded: her reason to call is
/// something she already wrote down.
fn call(cfg: &Config) -> Result<()> {
    let Some(line) = cfg.line()?.filter(|_| cfg.calls) else { return Ok(()) };
    let store = Store::open(&cfg.db(line))?;
    let now = chrono::Local::now().timestamp();
    let running = store.meta("alive")?.and_then(|s| s.parse::<i64>().ok()).is_some_and(|t| now - t < 90)
        && store.meta("closed")?.as_deref() == Some("no");
    if !running && Mind::wants_to_call(&store, now)? {
        store.set_meta("ringing", &now.to_string())?;
        store.set_meta("called", &now.to_string())?;
        ui::notify("Kurisu is calling", "Open Amadeus in the next 15 minutes to answer.");
    }
    Ok(())
}

/// Install or remove the timer that lets her call.
fn calls(on: bool) -> Result<()> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"), Into::into)
        .join("systemd/user");
    let ctl = |a: &[&str]| -> Result<()> {
        if std::process::Command::new("systemctl").arg("--user").args(a).stderr(std::process::Stdio::null()).status()?.success() {
            return Ok(());
        }
        bail!("systemctl --user {} didn't work", a.join(" "))
    };
    if on {
        std::fs::create_dir_all(&dir)?;
        let exe = std::env::current_exe()?;
        std::fs::write(
            dir.join("amadeus-call.service"),
            format!("[Unit]\nDescription=Kurisu may call\n\n[Service]\nType=oneshot\nExecStart=\"{}\" call\n", exe.display()),
        )?;
        std::fs::write(
            dir.join("amadeus-call.timer"),
            "[Unit]\nDescription=Kurisu may call\n\n[Timer]\nOnBootSec=20min\nOnUnitActiveSec=47min\nRandomizedDelaySec=25min\n\n[Install]\nWantedBy=timers.target\n",
        )?;
        ctl(&["daemon-reload"])?;
        ctl(&["enable", "--now", "amadeus-call.timer"])?;
        println!("She may call while the app is closed. `amadeus calls off` stops that.");
    } else {
        ctl(&["disable", "--now", "amadeus-call.timer"]).ok();
        for f in ["amadeus-call.service", "amadeus-call.timer"] {
            std::fs::remove_file(dir.join(f)).ok();
        }
        ctl(&["daemon-reload"]).ok();
        println!("She won't call while the app is closed. For calls inside the app, set `calls = false` in the settings file.");
    }
    Ok(())
}

/// Memory of a running program in GB, from the kernel.
fn resident(pid: &str) -> f64 {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let kb = s.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok());
    kb.unwrap_or(0.0) / 1_048_576.0
}

fn graphics() -> Option<(f64, f64)> {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=memory.used,memory.total", "--format=csv,noheader,nounits"])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    let (used, total) = s.lines().next()?.split_once(',')?;
    Some((used.trim().parse::<f64>().ok()? / 1024.0, total.trim().parse::<f64>().ok()? / 1024.0))
}

/// Everything loaded at once, the way it runs, and measured.
fn bench(cfg: &Config) -> Result<()> {
    let before = graphics();
    let model = llm::connect(&cfg.model)?;
    model.ready()?;
    println!("brain     {}", model.name());
    let speed = |what: &str, prompt: String, n: u32| -> Result<()> {
        let ask =
            llm::Ask { messages: vec![llm::Msg::user(prompt)], temperature: 0.0, max_tokens: n, schema: None, lane: llm::Lane::Other };
        let (t, mut first, mut k) = (std::time::Instant::now(), None, 0);
        model.chat(&ask, &mut |_| {
            first.get_or_insert(t.elapsed());
            k += 1;
            true
        })?;
        let first = first.unwrap_or_default().as_secs_f64();
        println!(
            "{what}  first word after {first:.1} s, then {:.1} tokens a second",
            f64::from(k - 1) / (t.elapsed().as_secs_f64() - first).max(0.001)
        );
        Ok(())
    };
    speed("  short ", "Count from one to thirty in words.".into(), 80)?;
    speed(
        "  long  ",
        format!("{}\nSum this up in one sentence.", "Sleep moves memories from short-term to long-term storage. ".repeat(180)),
        60,
    )?;
    let lab = tempdir()?;
    let mut mind = Mind::new(Store::open(&lab.join("bench.db"))?, Line::Amadeus, model.clone())?;
    mind.drafts = cfg.model.drafts.max(1);
    let line = {
        let mut last = String::new();
        for (i, q) in ["hey", "why is the sky dark at night?"].iter().enumerate() {
            let t = std::time::Instant::now();
            last = mind.turn(q, &mut |_| {})?;
            println!("  reply {} ({} drafts) in {:.1} s", i + 1, mind.drafts, t.elapsed().as_secs_f64());
        }
        last
    };
    let t = std::time::Instant::now();
    let aloud = mind.aloud(&line)?.map_or("これはテストです。聞こえていますか。".to_string(), |l| l.0);
    println!("  turned into Japanese in {:.1} s", t.elapsed().as_secs_f64());
    if speech::installed(&speech::folder()) {
        let t = std::time::Instant::now();
        let mut s = speech::Speaker::open(&speech::folder(), &cfg.voice.name, cfg.voice.threads)?;
        let load = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let a = s.say_all(&aloud, "落ち着いて、淡々と。")?;
        let (took, long) = (t.elapsed().as_secs_f64(), a.len() as f64 / f64::from(speech::RATE));
        println!("voice     Irodori-TTS v4.1-Small-MF int8, \"{}\", on the processor", cfg.voice.name);
        println!("  loaded in {load:.1} s, {long:.1} s of speech in {took:.1} s ({:.1} times real time)", long / took);
        if ears::file(&cfg.voice.ears).exists() {
            let mut e = ears::Ears::open(&ears::file(&cfg.voice.ears), 4)?;
            let sound = ears::read_wav(&speech::wav(&a))?;
            let t = std::time::Instant::now();
            e.write_down(&sound, Some("ja"))?;
            println!("hearing   Whisper {}, {long:.1} s of speech written down in {:.1} s", cfg.voice.ears, t.elapsed().as_secs_f64());
        }
        report(before);
    } else {
        report(before);
    }
    std::fs::remove_dir_all(lab)?;
    Ok(())
}

fn tempdir() -> Result<std::path::PathBuf> {
    let d = std::env::temp_dir().join(format!("amadeus-bench-{}", std::process::id()));
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn report(before: Option<(f64, f64)>) {
    let brain = llm::pid().map_or(0.0, |p| resident(&p.to_string()));
    println!("memory    brain {brain:.1} GB, app with voice and hearing {:.1} GB", resident("self"));
    match (before, graphics()) {
        (Some(b), Some(n)) => println!("graphics  {:.1} GB of {:.1} GB used, {:.1} GB of it before she started", n.0, n.1, b.0),
        _ => println!("graphics  no NVIDIA card found"),
    }
}

fn doctor(cfg: &Config) -> Result<()> {
    let line = line_or(cfg)?;
    let store = Store::open(&cfg.db(line))?;
    let (m, f, e) = store.counts()?;
    println!("line     {}", line.key());
    println!("memory   {} ({m} messages, {f} facts, {e} episodes)", cfg.db(line).display());
    println!("intact   {}", if store.healthy()? { "yes" } else { "NO, restore a backup" });
    let model = llm::connect(&cfg.model)?;
    model.ready()?;
    let t = std::time::Instant::now();
    let mut n = 0;
    let ask = llm::Ask {
        messages: vec![llm::Msg::user("Count from one to twenty in words.")],
        temperature: 0.0,
        max_tokens: 60,
        schema: None,
        lane: llm::Lane::Other,
    };
    let mut first = None;
    model.chat(&ask, &mut |_| {
        n += 1;
        first.get_or_insert(t.elapsed());
        true
    })?;
    let rest = t.elapsed() - first.unwrap_or_default();
    println!(
        "model    {} on {}, about {:.0} tokens a second",
        model.name(),
        cfg.model.backend,
        f64::from(n) / rest.as_secs_f64().max(0.001)
    );
    Ok(())
}

/// The same mind as the app, driven by lines of text.
fn pipe(cfg: &Config) -> Result<()> {
    let mut mind = wake(cfg)?;
    let out = |v: serde_json::Value| {
        let mut o = std::io::stdout().lock();
        writeln!(o, "{v}").and_then(|_| o.flush()).ok();
    };
    mind.digest()?;
    mind.wake(&mut |_| {})?;
    let (mut mouth, mut ear, mut last) = (None, None, String::new());
    out(json!({"ready": true, "mood": mind.mood()?}));
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        match line.trim() {
            "" => {}
            "/sleep" => {
                let r = mind.sleep(&mut |_| {})?;
                out(json!({"slept": r, "mood": mind.mood()?}));
            }
            // Say the last reply into a file, listen to it, and compare.
            t if t.starts_with("/aloud ") => {
                let Some((ja, how)) = mind.aloud(&last)? else {
                    out(json!({"aloud": null}));
                    continue;
                };
                if mouth.is_none() {
                    mouth = Some(speech::Speaker::open(&speech::folder(), &cfg.voice.name, cfg.voice.threads)?);
                    ear = Some(ears::Ears::open(&ears::file(&cfg.voice.ears), 4)?);
                }
                let wav = speech::wav(&mouth.as_mut().unwrap().say_all(&ja, how)?);
                std::fs::write(&t[7..], &wav)?;
                let heard = ear.as_mut().unwrap().write_down(&ears::read_wav(&wav)?, Some("ja"))?;
                let differs = amadeus::japanese::differs(&ja, &heard);
                out(json!({"aloud": ja, "how": how, "heard": heard, "differs": differs, "same": mind.same_meaning(&last, &heard)?}));
            }
            t if t.starts_with("/read ") => {
                let text = amadeus::critique::read(&t[6..])?;
                let r = mind.critique(t[6..].rsplit('/').next().unwrap_or("it"), &text, &mut |_| {})?;
                out(json!({"critique": r}));
            }
            "/call" => {
                last = mind.call(&mut |_| {})?;
                out(json!({"call": last}));
            }
            text => {
                last = mind.turn(text, &mut |e| match e {
                    Event::Stage(s) => out(json!({"stage": s})),
                    Event::Thought(t) => out(json!({"thought": t})),
                    Event::Mood(m) => out(json!({"mood": m})),
                    Event::Draft(s) => out(json!({"draft": s})),
                    Event::Say(s) => out(json!({"say": s})),
                    Event::Done(r) => out(json!({"reply": r})),
                    Event::Read => out(json!({"read": true})),
                    Event::Left(t) => out(json!({"left_until": t})),
                })?;
                let learned: Vec<_> = mind.digest()?.into_iter().map(|l| json!({"fact": l.text, "instead_of": l.instead_of})).collect();
                out(json!({"saved": true, "learned": learned, "redrafts": mind.redrafts, "fallbacks": mind.fallbacks}));
            }
        }
    }
    Ok(())
}

/// Speak a line of Japanese into a file, for tests: say FILE TEXT [HOW] [VOICE]
fn say() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let [file, text, rest @ ..] = &a[..] else { bail!("say FILE TEXT [HOW] [VOICE]") };
    let t = std::time::Instant::now();
    let mut s = speech::Speaker::open(&speech::folder(), rest.get(1).map_or("2-low", |v| v), 4)?;
    let open = t.elapsed();
    s.seed(11);
    let audio = s.say_all(text, rest.first().map_or("", |h| h))?;
    std::fs::write(file, speech::wav(&audio))?;
    let long = audio.len() as f32 / speech::RATE as f32;
    println!("{long:.1} s of speech in {:.1} s, after {:.1} s of loading", (t.elapsed() - open).as_secs_f32(), open.as_secs_f32());
    Ok(())
}

/// Write down what a WAV file says, for tests: hear FILE [LANGUAGE]
fn hear() -> Result<()> {
    let Some(file) = std::env::args().nth(2) else { bail!("hear FILE [LANGUAGE]") };
    let mut e = ears::Ears::open(&ears::file("small"), 4)?;
    println!("{}", e.write_down(&ears::read_wav(&std::fs::read(file)?)?, std::env::args().nth(3).as_deref())?);
    Ok(())
}

/// Save as fast as possible and report each save once it is safe. The crash test kills
/// this mid-write and checks that every reported save is still there.
fn save_loop(cfg: &Config) -> Result<()> {
    let mut store = Store::open(&cfg.db(line_or(cfg)?))?;
    let mut out = std::io::stdout().lock();
    for i in 0.. {
        let text = format!("Crash test memory number {i}");
        let m = store.add_message(i, false, &text)?;
        let f = Fact { text: text.clone(), quote: text.clone(), importance: 0.5, vec: embed::embed(&text), ..Fact::default() };
        let id = store.learn(m, &[(f, None)], &[], i)?[0];
        writeln!(out, "{id}")?;
        out.flush()?;
    }
    Ok(())
}
