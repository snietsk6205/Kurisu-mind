use amadeus::config::{self, Config};
use amadeus::mind::{Event, Mind};
use amadeus::persona::Line;
use amadeus::store::{Fact, Store};
use amadeus::{embed, llm, ui};
use anyhow::{Result, bail};
use serde_json::json;
use std::io::{BufRead, IsTerminal, Write};

const HELP: &str = "\
amadeus            talk to her
amadeus setup      write the settings file and fetch the model
amadeus doctor     check that everything works
amadeus sleep      sort today's chat into long-term memory
amadeus facts      print what she knows about you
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
            ui::run(mind, name, cfg.auto_sleep)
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
    Ok(())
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
    out(json!({"ready": true, "mood": mind.mood()?}));
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        match line.trim() {
            "" => {}
            "/sleep" => {
                let r = mind.sleep(&mut |_| {})?;
                out(json!({"slept": r, "mood": mind.mood()?}));
            }
            text => {
                mind.turn(text, &mut |e| match e {
                    Event::Stage(s) => out(json!({"stage": s})),
                    Event::Thought(t) => out(json!({"thought": t})),
                    Event::Mood(m) => out(json!({"mood": m})),
                    Event::Draft(s) => out(json!({"draft": s})),
                    Event::Say(s) => out(json!({"say": s})),
                    Event::Done(r) => out(json!({"reply": r})),
                })?;
                let learned: Vec<_> = mind.digest()?.into_iter().map(|l| json!({"fact": l.text, "instead_of": l.instead_of})).collect();
                out(json!({"saved": true, "learned": learned, "redrafts": mind.redrafts, "fallbacks": mind.fallbacks}));
            }
        }
    }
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
