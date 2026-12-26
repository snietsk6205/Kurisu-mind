//! The real app in a real terminal: tmux holds the screen, and two silent sound devices
//! stand in for the loudspeaker and the microphone. Everything printed is what was on it.

use crate::{Her, Report, binary, fresh_home};
use amadeus::store::Store;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DAY: i64 = 24 * 3600;

fn run(c: &str, args: &[&str]) -> Result<String> {
    let o = Command::new(c).args(args).stderr(Stdio::null()).output().with_context(|| format!("{c} isn't installed"))?;
    Ok(String::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

fn tmux(args: &[&str]) -> Result<String> {
    run("tmux", &[&["-L", "amadeus-exam"], args].concat())
}

fn key(k: &[&str]) -> Result<()> {
    tmux(&[&["send-keys", "-t", "her"], k].concat()).map(drop)
}

fn look() -> Result<String> {
    tmux(&["capture-pane", "-p", "-t", "her"])
}

fn write(text: &str) -> Result<()> {
    key(&["-l", text])?;
    std::thread::sleep(Duration::from_millis(300));
    key(&["Enter"])
}

fn show(what: &str, screen: &str) {
    println!("\n  --- {what}");
    screen.lines().map(str::trim_end).for_each(|l| println!("  | {l}"));
}

/// The last thing she typed, as far as it has got.
fn hers(screen: &str) -> String {
    let l: Vec<&str> = screen.lines().collect();
    let Some(i) = l.iter().rposition(|l| l.trim() == "Kurisu") else { return String::new() };
    l[i + 1..]
        .iter()
        .map(|l| l.trim())
        .take_while(|l| !l.is_empty() && !l.starts_with(['╭', '│', '╰', '∙']) && !japanese(l))
        .collect::<Vec<_>>()
        .join(" ")
}

fn japanese(s: &str) -> bool {
    s.chars().filter(|c| matches!(*c, 'ぁ'..='ん' | 'ァ'..='ヶ')).count() > 2
}

/// The Japanese under her last reply.
fn aloud(screen: &str) -> String {
    let l: Vec<&str> = screen.lines().collect();
    let Some(i) = l.iter().rposition(|l| l.trim() == "Kurisu") else { return String::new() };
    l[i + 1..].iter().map(|l| l.trim()).skip_while(|l| !japanese(l)).take_while(|l| !l.is_empty() && !l.starts_with('╭')).collect()
}

/// Watch until she's finished. Returns whether she deleted something she had typed, and the
/// moment she did.
fn watch() -> Result<Option<(String, String)>> {
    let (began, mut last, mut deleted, mut calm) = (Instant::now(), String::new(), None, 0);
    while began.elapsed() < Duration::from_secs(900) {
        std::thread::sleep(Duration::from_millis(70));
        let s = look()?;
        let now = hers(&s);
        if deleted.is_none() && last.len() > now.len() + 1 && now.len() > 1 && last.starts_with(&now) {
            deleted = Some((last.clone(), now.clone()));
        }
        last = now;
        calm = if s.lines().last().is_some_and(|l| l.contains("enter sends")) && began.elapsed() > Duration::from_secs(2) {
            calm + 1
        } else {
            0
        };
        if calm > 12 {
            return Ok(deleted);
        }
    }
    bail!("the app stayed busy for 15 minutes")
}

/// Wait for something to show up on the screen. Returns the last look either way.
fn until(seconds: u64, seen: impl Fn(&str) -> bool) -> Result<String> {
    let began = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(150));
        let s = look()?;
        if seen(&s) || began.elapsed() > Duration::from_secs(seconds) {
            return Ok(s);
        }
    }
}

struct Sound(Vec<String>);

impl Sound {
    /// Two devices of our own. The computer's real ones aren't touched.
    fn new() -> Option<Self> {
        let mut m = Vec::new();
        for name in ["amadeus_out", "amadeus_in"] {
            let id = run("pactl", &["load-module", "module-null-sink", &format!("sink_name={name}")]).ok()?;
            id.parse::<u32>().ok()?;
            m.push(id);
        }
        Some(Self(m))
    }

    fn talking() -> bool {
        run("pactl", &["list", "short", "sink-inputs"]).is_ok_and(|s| !s.is_empty())
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        for m in &self.0 {
            run("pactl", &["unload-module", m]).ok();
        }
    }
}

fn open(home: &Path, bin: &Path, skew: i64) -> Result<()> {
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let mut env = vec![
        format!("PATH={path}"),
        format!("AMADEUS_HOME={}", home.display()),
        format!("AMADEUS_CLOCK_SKEW={skew}"),
        "PULSE_SINK=amadeus_out".into(),
        "PULSE_SOURCE=amadeus_in.monitor".into(),
        "COLORTERM=truecolor".into(),
        "LANG=C.UTF-8".into(),
    ];
    for k in ["LD_LIBRARY_PATH", "AMADEUS_SPEECH", "AMADEUS_EARS", "TZ"] {
        if let Ok(v) = std::env::var(k) {
            env.push(format!("{k}={v}"));
        }
    }
    let app = binary().display().to_string();
    let mut c: Vec<&str> = vec!["-u", "new-session", "-d", "-s", "her", "-x", "118", "-y", "42", "env"];
    c.extend(env.iter().map(String::as_str));
    c.push(&app);
    tmux(&c).map(drop)
}

fn close() -> Result<()> {
    key(&["C-u"])?;
    write("/quit")?;
    std::thread::sleep(Duration::from_secs(5));
    tmux(&["kill-server"]).map(drop)
}

pub fn screen(rep: &mut Report) -> Result<()> {
    println!("\n== 11. The app on a real screen");
    let home = fresh_home("screen")?;
    // Desktop notifications are caught here, so that there's something to print.
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin)?;
    let caught = home.join("notifications.txt");
    let fake = bin.join("notify-send");
    std::fs::write(&fake, format!("#!/bin/sh\nshift 2\necho \"$1: $2\" >> '{}'\n", caught.display()))?;
    Command::new("chmod").arg("755").arg(&fake).status()?;
    tmux(&["kill-server"]).ok();
    let sound = Sound::new();

    open(&home, &bin, 0)?;
    std::thread::sleep(Duration::from_secs(3));
    let ask = look()?;
    show("first start", &ask);
    key(&["2", "Enter"])?;
    let (began, mut boot, mut wide) = (Instant::now(), String::new(), String::new());
    while began.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(80));
        let s = look()?;
        if s.contains("memory intact") && s.contains("first contact") {
            boot = s.clone();
        }
        if s.contains("world line") && s.contains("Write to her") {
            wide = s;
            break;
        }
    }
    show("boot sequence", &boot);
    show("connected", &wide);
    rep.add("asks for a world line, then boots", ask.contains("Which Kurisu") && !boot.is_empty(), String::new());
    rep.add("shows signal and world line number", wide.contains("world line") && wide.contains("AMADEUS"), String::new());
    watch()?;

    // Talk until she has been seen deleting something.
    let mut deleted = None;
    for m in [
        "hey",
        "i put pineapple on lasagna today",
        "is a tomato a fruit or are you going to be difficult about it",
        "my laptop fan sounds like a helicopter",
        "what's the most overrated invention",
        "i think i'd be a good astronaut",
        "tell me something you'd never tell your boss",
    ] {
        write(m)?;
        deleted = watch()?;
        println!("  them: {m}\n  KURISU: {}", hers(&look()?));
        if deleted.is_some() {
            break;
        }
    }
    // Deleting only counts if she then wrote something else.
    let after = hers(&look()?);
    let rewrote = deleted.as_ref().is_some_and(|(a, _)| !after.is_empty() && !after.starts_with(a.as_str()));
    if let Some((a, b)) = &deleted {
        println!("  she had typed \"{a}\" and was deleting it, down to \"{b}\". Then she wrote \"{after}\"");
    }
    rep.add("types, deletes and rewrites", rewrote, String::new());

    write("/diary")?;
    watch()?;
    let diary = hers(&look()?);
    key(&["Tab"])?;
    std::thread::sleep(Duration::from_millis(400));
    show("her mind, after being asked for the diary", &look()?);
    key(&["Tab"])?;
    println!("  she answers: {diary}");

    if sound.is_some() {
        audio(&home, rep)?;
    } else {
        rep.add("speaks, listens and can be interrupted", false, "no PulseAudio or PipeWire here".into());
    }
    close()?;

    // A day passes. She has news, so she calls.
    Her::wake_as("amadeus", DAY, &home)?.kill();
    // While the app is open, or was a minute ago, the timer keeps quiet.
    let later = DAY + 600;
    let o = Command::new(binary())
        .arg("call")
        .env("AMADEUS_HOME", &home)
        .env("AMADEUS_CLOCK_SKEW", later.to_string())
        .env("TZ", afternoon())
        .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()))
        .status()?;
    let note = std::fs::read_to_string(&caught).unwrap_or_default();
    println!("\n  notification: {}", note.trim());
    if note.trim().is_empty() {
        let s = Store::open(&home.join("memory-amadeus.db"))?;
        let news = s.items(80)?.iter().filter(|i| i.kind == "news" && !i.told).count();
        println!(
            "  none. News to tell: {news}, called: {:?}, away: {:?}, alive: {:?}",
            s.meta("called")?,
            s.meta("away")?,
            s.meta("alive")?
        );
    }
    open(&home, &bin, later + 30)?;
    let (began, mut ring) = (Instant::now(), String::new());
    while began.elapsed() < Duration::from_secs(120) && !ring.contains("incoming call") {
        std::thread::sleep(Duration::from_millis(150));
        ring = look()?;
    }
    show("she calls", &ring);
    // The popup hides part of the chat, so her last line comes from her memory file.
    let store = Store::open(&home.join("memory-amadeus.db"))?;
    let last = || -> Result<(i64, String)> { Ok(store.recent(1)?.pop().map_or((0, String::new()), |m| (m.id, m.text))) };
    let before = last()?.0;
    key(&["Enter"])?;
    let began = Instant::now();
    while last()?.0 == before && began.elapsed() < Duration::from_secs(900) {
        std::thread::sleep(Duration::from_millis(300));
    }
    watch()?;
    let (id, said) = last()?;
    println!("  she says: {said}");
    write("/notebook")?;
    // Every page is dated, and starts with the question it's about.
    let dated = regex::Regex::new(r"\d{1,2} [A-Z][a-z]+ 20\d\d, \w+")?;
    let book = until(60, |s| dated.is_match(s))?;
    show("her notebook", &book);
    close()?;
    rep.add(
        "calls, with a notification",
        o.success() && note.contains("calling") && ring.contains("incoming call") && said.len() > 10 && id != before,
        String::new(),
    );
    rep.add("shows her notebook", dated.is_match(&book), String::new());
    Ok(())
}

/// A time zone where it's afternoon. She doesn't call at night.
fn afternoon() -> String {
    let h = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 3600 % 24) as i64;
    let ahead = (15 - h + 36) % 24 - 12;
    // POSIX counts the other way round.
    format!("XXX{}", -ahead)
}

fn audio(home: &Path, rep: &mut Report) -> Result<()> {
    let hear = |f: &PathBuf| run(&binary().display().to_string(), &["hear", &f.display().to_string(), "ja"]);
    let record = home.join("heard.raw");
    let mut rec = Command::new("parec")
        .args(["-d", "amadeus_out.monitor", "--raw", "--rate=24000", "--channels=1", "--format=s16le"])
        .stdout(std::fs::File::create(&record)?)
        .spawn()?;
    write("why is the sky dark at night?")?;
    watch()?;
    let until = Instant::now();
    while !Sound::talking() && until.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(1500));
    show("she speaks", &look()?);
    while Sound::talking() && until.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_millis(200));
    }
    rec.kill()?;
    rec.wait()?;
    let line = aloud(&look()?);
    let pcm = std::fs::read(&record)?;
    let loud: Vec<f32> =
        pcm.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).skip_while(|x| x.abs() < 0.01).collect();
    let wav = home.join("heard.wav");
    std::fs::write(&wav, amadeus::speech::wav(&loud))?;
    let heard = hear(&wav)?;
    let off = amadeus::japanese::differs(&line, &heard);
    println!("  her line:   {line}\n  recorded:   {heard}\n  {:.0}% of characters differ", off * 100.0);
    rep.add("speaks out loud", off < 0.25 && !line.is_empty(), format!("{:.1} s recorded", loud.len() as f64 / 24_000.0));

    // Talk back. The question is spoken by another of the six voices.
    let q = home.join("question.wav");
    let words = "時間を戻せるとしたら、何をしますか。";
    run(&binary().display().to_string(), &["say", &q.display().to_string(), words, "", "3-bright"])?;
    key(&["F2"])?;
    std::thread::sleep(Duration::from_millis(1500));
    run("paplay", &["-d", "amadeus_in", &q.display().to_string()])?;
    let (began, mut wrote) = (Instant::now(), String::new());
    while began.elapsed() < Duration::from_secs(300) && !japanese(&wrote) {
        std::thread::sleep(Duration::from_millis(300));
        let s = look()?;
        wrote = s.lines().rev().take(4).filter(|l| l.contains('│')).collect();
    }
    let wrote = wrote.replace('│', "").trim().to_string();
    println!(
        "\n  spoken into the microphone: {words}\n  written down:               {wrote}   (after {:.0} s)",
        began.elapsed().as_secs_f64()
    );
    rep.add("listens to the microphone", amadeus::japanese::differs(words, &wrote) < 0.2, String::new());
    key(&["Enter"])?;
    let began = Instant::now();
    while !Sound::talking() && began.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(30));
    }
    let started = Sound::talking();
    std::thread::sleep(Duration::from_millis(900));
    let cut = Instant::now();
    key(&["Escape"])?;
    while Sound::talking() && cut.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let ms = cut.elapsed().as_millis();
    println!("  she answers: {}\n  Esc: silent after {ms} ms", hers(&look()?));
    rep.add("can be interrupted", started && ms < 500, format!("{ms} ms"));
    watch()?;
    write("sorry, go on")?;
    watch()?;
    println!("  them: sorry, go on\n  KURISU: {}", hers(&look()?));
    Ok(())
}
