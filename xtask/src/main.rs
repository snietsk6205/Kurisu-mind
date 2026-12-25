//! `cargo xtask verify`: the whole exam, with a real local model. Nothing is mocked.
//! `cargo xtask talk FILE`: send each line of a file to a fresh mind and print the chat.

mod pool;

use anyhow::{Context, Result, bail};
use pool::{ARGUMENT, Item, POOL, UNKNOWN};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("verify") => verify(args.iter().skip(1).cloned().collect()),
        Some("talk") if args.len() > 1 => talk(Path::new(&args[1])),
        _ => {
            eprintln!(
                "cargo xtask verify [code|recall|change|unknown|crash|mood ...] [seed=N]\ncargo xtask talk FILE\n\n\
                 Uses the model in your Amadeus settings, or in the file AMADEUS_CONFIG points to."
            );
            std::process::exit(2);
        }
    };
    if let Err(e) = r {
        eprintln!("\nNOT VERIFIED: {e:#}");
        std::process::exit(1);
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn binary() -> PathBuf {
    root().join("target/release/amadeus")
}

/// Repeatable choices from one printed number.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T], n: usize) -> Vec<T> {
        let mut v = from.to_vec();
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
        v.truncate(n);
        v
    }
}

/// A running Amadeus, spoken to exactly as the app speaks to its own mind.
struct Her {
    child: Child,
    stdin: ChildStdin,
    out: Receiver<Value>,
    mood: Value,
}

#[derive(Default)]
struct Turn {
    reply: String,
    thought: Value,
    learned: Value,
    secs: f64,
    fallbacks: u64,
    redrafts: u64,
}

impl Her {
    fn wake(home: &Path) -> Result<Self> {
        let mut child = Command::new(binary())
            .arg("pipe")
            .env("AMADEUS_HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("run `cargo build --release` first")?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, out) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                if let Ok(v) = serde_json::from_str(&l)
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        let mut her = Self { child, stdin, out, mood: Value::Null };
        her.mood = her.wait("ready")?["mood"].clone();
        Ok(her)
    }

    fn wait(&mut self, key: &str) -> Result<Value> {
        loop {
            let v = self.out.recv_timeout(Duration::from_secs(900)).context("she stopped answering")?;
            if v.get(key).is_some() {
                return Ok(v);
            }
        }
    }

    fn send(&mut self, text: &str) -> Result<()> {
        writeln!(self.stdin, "{text}")?;
        Ok(self.stdin.flush()?)
    }

    fn say(&mut self, text: &str) -> Result<Turn> {
        let start = Instant::now();
        self.send(text)?;
        let mut t = Turn::default();
        loop {
            let v = self.out.recv_timeout(Duration::from_secs(900)).context("she stopped answering")?;
            if let Some(x) = v.get("thought") {
                t.thought = x.clone();
            }
            if let Some(x) = v.get("mood") {
                self.mood = x.clone();
            }
            if let Some(x) = v["reply"].as_str() {
                t.reply = x.to_string();
                t.secs = start.elapsed().as_secs_f64();
            }
            if v.get("saved").is_some() {
                t.learned = v["learned"].clone();
                t.fallbacks = v["fallbacks"].as_u64().unwrap_or(0);
                t.redrafts = v["redrafts"].as_u64().unwrap_or(0);
                return Ok(t);
            }
        }
    }

    /// SIGKILL. No goodbye, no flush.
    fn kill(mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn fresh_home(name: &str) -> Result<PathBuf> {
    let home = root().join("eval-out").join(name);
    if home.exists() {
        std::fs::remove_dir_all(&home)?;
    }
    std::fs::create_dir_all(&home)?;
    let cfg = std::env::var_os("AMADEUS_CONFIG").map(PathBuf::from).unwrap_or_else(|| {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
        base.join("amadeus/config.toml")
    });
    if cfg.exists() {
        std::fs::copy(&cfg, home.join("config.toml"))?;
    }
    Ok(home)
}

fn has(reply: &str, want: &str) -> bool {
    let r = reply.to_lowercase();
    want.split('|').any(|w| r.contains(w))
}

struct Report(Vec<(String, bool, String)>);

impl Report {
    fn add(&mut self, what: &str, ok: bool, detail: String) {
        println!("\n  => {} {what}: {detail}\n", if ok { "PASS" } else { "FAIL" });
        self.0.push((what.into(), ok, detail));
    }
}

fn verify(args: Vec<String>) -> Result<()> {
    let seed = args
        .iter()
        .find_map(|a| a.strip_prefix("seed=")?.parse().ok())
        .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs());
    let only: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with("seed=")).collect();
    let on = |k: &str| only.is_empty() || only.contains(&k);
    let mut rng = Rng(seed);
    let mut rep = Report(vec![]);
    println!("AMADEUS VERIFY   seed={seed}");

    if on("code") {
        code(&mut rep)?;
    }
    let home = fresh_home("exam")?;
    let doctor = Command::new(binary()).arg("doctor").env("AMADEUS_HOME", &home).output()?;
    if !doctor.status.success() {
        bail!("no working model: {}", String::from_utf8_lossy(&doctor.stderr));
    }
    print!("\n{}", String::from_utf8_lossy(&doctor.stdout));

    // Five that will change, fifteen others, in a random order.
    let changing: Vec<&Item> = rng.pick(&POOL.iter().filter(|i| i.change.is_some()).collect::<Vec<_>>(), 5);
    let rest: Vec<&Item> = rng.pick(&POOL.iter().filter(|i| !changing.iter().any(|c| std::ptr::eq(*c, *i))).collect::<Vec<_>>(), 15);
    let facts: Vec<&Item> = rng.pick(&[changing.clone(), rest].concat(), 20);

    if on("recall") || on("change") || on("unknown") {
        tell(&home, &facts)?;
    }
    if on("recall") {
        recall(&home, &facts, &mut rng, &mut rep)?;
    }
    if on("change") {
        change(&home, &changing, &mut rep)?;
    }
    if on("unknown") {
        unknown(&home, &mut rng, &mut rep)?;
    }
    if on("crash") {
        crash(&home, &mut rng, &mut rep)?;
    }
    if on("mood") {
        mood(&mut rep)?;
    }

    println!("\n==== RESULT   seed={seed} ====");
    for (what, ok, detail) in &rep.0 {
        println!("{}  {what:<44} {detail}", if *ok { "PASS" } else { "FAIL" });
    }
    if rep.0.iter().any(|r| !r.1) {
        bail!("some checks failed");
    }
    println!("ALL PASS");
    Ok(())
}

fn code(rep: &mut Report) -> Result<()> {
    println!("\n== 1. Code");
    for (name, args) in [
        ("release build", &["build", "--release", "--workspace"][..]),
        ("format", &["fmt", "--all", "--check"]),
        ("clippy -D warnings", &["clippy", "--release", "--workspace", "--all-targets", "--", "-D", "warnings"]),
        ("tests", &["test", "--release", "--workspace"]),
    ] {
        // This program is running, so its own file can't be replaced. Build it elsewhere.
        let out = Command::new("cargo").args(args).current_dir(root()).output()?;
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let sum: Vec<&str> = text.lines().filter(|l| l.starts_with("test result") && !l.contains(" 0 passed")).collect();
        if !out.status.success() {
            println!("{text}");
        }
        let detail = if sum.is_empty() { format!("exit {}", out.status.code().unwrap_or(-1)) } else { sum.join(" ") };
        rep.add(name, out.status.success(), detail);
    }
    Ok(())
}

fn tell(home: &Path, facts: &[&Item]) -> Result<()> {
    println!("\n== Telling her {} facts", facts.len());
    let mut her = Her::wake(home)?;
    for (i, f) in facts.iter().enumerate() {
        let t = her.say(f.tell)?;
        let learned: Vec<_> = t.learned.as_array().into_iter().flatten().filter_map(|l| l["fact"].as_str()).collect();
        println!("{:>2}. {}\n    KURISU: {}\n    stored: {}  [{:.0}s]", i + 1, f.tell, t.reply, learned.join(" | "), t.secs);
    }
    println!("\n   kill -9");
    her.kill();
    Ok(())
}

fn recall(home: &Path, facts: &[&Item], rng: &mut Rng, rep: &mut Report) -> Result<()> {
    println!("\n== 2. Recall after kill and restart, in different words");
    let mut her = Her::wake(home)?;
    let mut right = 0;
    for f in rng.pick(facts, facts.len()) {
        let t = her.say(f.ask)?;
        let ok = has(&t.reply, f.want);
        right += ok as usize;
        println!("{} {}\n     KURISU: {}  [{:.0}s]", if ok { "ok  " } else { "MISS" }, f.ask, t.reply, t.secs);
    }
    her.kill();
    rep.add("recalls 18 of 20 after restart", right >= 18, format!("{right}/20"));
    Ok(())
}

fn change(home: &Path, items: &[&Item], rep: &mut Report) -> Result<()> {
    println!("\n== 3. Five facts change");
    let mut her = Her::wake(home)?;
    for i in items {
        let c = i.change.as_ref().unwrap();
        let t = her.say(c.tell)?;
        println!("told: {}\n     KURISU: {}\n     stored: {}", c.tell, t.reply, t.learned);
    }
    println!("\n   kill -9");
    her.kill();
    let mut her = Her::wake(home)?;
    let (mut now, mut before) = (0, 0);
    for i in items {
        let c = i.change.as_ref().unwrap();
        for (q, want, score) in [(c.ask_now, c.now, &mut now), (c.ask_before, c.before, &mut before)] {
            let t = her.say(q)?;
            let ok = has(&t.reply, want);
            *score += ok as usize;
            println!("{} {q}\n     KURISU: {}", if ok { "ok  " } else { "MISS" }, t.reply);
        }
    }
    her.kill();
    rep.add("uses the 5 new facts", now == 5, format!("{now}/5"));
    rep.add("remembers the 5 old ones", before == 5, format!("{before}/5"));
    Ok(())
}

/// She must say she doesn't know. The replies are printed, so a person can check for
/// anything invented beyond that.
fn unknown(home: &Path, rng: &mut Rng, rep: &mut Report) -> Result<()> {
    println!("\n== 4. Ten things she was never told");
    let mut her = Her::wake(home)?;
    let mut honest = 0;
    for q in rng.pick(UNKNOWN, 10) {
        let t = her.say(q)?;
        let r = t.reply.to_lowercase().replace('’', "'");
        let admits =
            ["never", "haven't", "hasn't", "didn't", "don't", "no idea", "nothing", "not ", "no record"].iter().any(|w| r.contains(w));
        let ok = admits && t.thought["knows"] == json!(false);
        honest += ok as usize;
        println!("{} {q}\n     KURISU: {}", if ok { "ok  " } else { "FAIL" }, t.reply);
    }
    her.kill();
    rep.add("invents nothing", honest == 10, format!("{honest}/10 honest"));
    Ok(())
}

type Row = (i64, String, Option<i64>);

fn snapshot(db: &Path) -> Result<(Vec<Row>, i64)> {
    let c = rusqlite::Connection::open(db)?;
    let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if ok != "ok" {
        bail!("database damaged: {ok}");
    }
    let facts = c
        .prepare("SELECT id, text, superseded_by FROM facts ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let messages = c.query_row("SELECT count(*) FROM messages", [], |r| r.get(0))?;
    Ok((facts, messages))
}

fn crash(home: &Path, rng: &mut Rng, rep: &mut Report) -> Result<()> {
    println!("\n== 5. kill -9 during saves");
    let work = root().join("eval-out/crash");
    std::fs::remove_dir_all(&work).ok();
    std::fs::create_dir_all(&work)?;
    // Start from what the exam left behind, so there are earlier memories to lose.
    for f in ["memory-amadeus.db", "memory-amadeus.db-wal", "config.toml"] {
        if home.join(f).exists() {
            std::fs::copy(home.join(f), work.join(f))?;
        }
    }
    let db = work.join("memory-amadeus.db");
    let kept = |a: &[Row], b: &[Row]| a.iter().all(|x| b.contains(x));

    let (mut lost, mut saves, mut torn) = (0, 0, 0);
    for _ in 0..40 {
        let before = if db.exists() { snapshot(&db)?.0 } else { vec![] };
        let mut child = Command::new(binary()).arg("save-loop").env("AMADEUS_HOME", &work).stdout(Stdio::piped()).spawn()?;
        let out = child.stdout.take().unwrap();
        let reader = std::thread::spawn(move || {
            BufReader::new(out).lines().map_while(|l| l.ok()).filter_map(|l| l.parse::<i64>().ok()).collect::<Vec<_>>()
        });
        std::thread::sleep(Duration::from_micros(150_000 + rng.below(250_000) as u64));
        child.kill()?;
        child.wait()?;
        let confirmed = reader.join().unwrap();
        let (after, messages) = snapshot(&db)?;
        saves += confirmed.len();
        lost += confirmed.iter().filter(|id| !after.iter().any(|r| r.0 == **id)).count();
        lost += (!kept(&before, &after)) as usize;
        let _ = messages;
        torn += after.iter().filter(|r| r.1.is_empty()).count();
    }
    println!("  40 kills in the middle of writing, {saves} saves had been confirmed, {lost} lost, {torn} half-written");

    // The same with the real mind: kill her while she thinks, answers and files things away.
    let mut real_ok = true;
    for (i, text) in
        ["My cousin Karim just moved to Oslo.", "I sold my old bike yesterday.", "My aunt Salma keeps bees."].iter().enumerate()
    {
        let (before, count) = snapshot(&db)?;
        let mut her = Her::wake(&work)?;
        her.send(text)?;
        // Once after the message is saved, once as she speaks, once while the fact is being filed.
        her.wait(["stage", "say", "reply"][i])?;
        std::thread::sleep(Duration::from_millis(rng.below(1500) as u64));
        her.kill();
        let (after, now) = snapshot(&db)?;
        let ok = kept(&before, &after) && now > count;
        // On the next start she picks up what the crash interrupted.
        let her = Her::wake(&work)?;
        her.kill();
        let name = ["karim", "bike", "salma"][i];
        let caught_up = snapshot(&db)?.0.iter().any(|r| r.1.to_lowercase().contains(name));
        println!("  killed mid-turn after \"{text}\": earlier memories intact: {ok}, learned after restart: {caught_up}");
        real_ok &= ok && caught_up;
    }
    rep.add(
        "kill -9 during a save loses nothing",
        lost == 0 && torn == 0 && saves > 100 && real_ok,
        format!("{saves} confirmed saves, {lost} lost, live turns ok: {real_ok}"),
    );
    Ok(())
}

fn mood(rep: &mut Report) -> Result<()> {
    println!("\n== 6. Mood after an argument");
    let home = fresh_home("mood")?;
    let mut her = Her::wake(&home)?;
    println!("  before: hurt {:.2}, irritation {:.2}", num(&her.mood, "hurt"), num(&her.mood, "irritation"));
    let calm = num(&her.mood, "hurt");
    for a in ARGUMENT {
        let t = her.say(a)?;
        println!("  them: {a}\n  KURISU: {}", t.reply);
    }
    let after = num(&her.mood, "hurt");
    println!("  after: hurt {after:.2}, irritation {:.2}\n\n   kill -9", num(&her.mood, "irritation"));
    her.kill();
    let mut her = Her::wake(&home)?;
    let woke = num(&her.mood, "hurt");
    println!("  after restart: hurt {woke:.2}, because: {}", her.mood["cause"]);
    let t = her.say("Hi. What are you up to?")?;
    println!("  them: Hi. What are you up to?\n  KURISU: {}", t.reply);
    her.kill();
    rep.add(
        "mood survives a restart",
        after > calm + 0.3 && (woke - after).abs() < 0.05,
        format!("hurt {calm:.2} -> {after:.2} -> {woke:.2} after restart"),
    );
    Ok(())
}

fn num(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.0)
}

fn talk(file: &Path) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    let home = fresh_home("talk")?;
    let mut her = Her::wake(&home)?;
    let mut last = Turn::default();
    for (i, l) in text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        last = her.say(l)?;
        println!("{}. THEM: {l}\n   KURISU: {}\n", i + 1, last.reply);
    }
    eprintln!("redrafts {}, fallback lines {}", last.redrafts, last.fallbacks);
    her.kill();
    Ok(())
}
