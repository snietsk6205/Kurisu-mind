//! Loudspeaker and microphone, through the small programs every Linux desktop has.
//! Stopping her is killing one of them, so it is instant.

use crate::ears;
use crate::speech::{self, RATE, Speaker, breaths};
use anyhow::{Context, Result, bail};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Samples in one bar of the wave on screen.
const BAR: usize = RATE as usize / 25;

fn start(tools: &[(&str, &[&str])], out: bool) -> Result<Child> {
    for (name, args) in tools {
        let mut c = Command::new(name);
        c.args(*args).stderr(Stdio::null());
        if out {
            c.stdin(Stdio::piped()).stdout(Stdio::null());
        } else {
            c.stdout(Stdio::piped()).stdin(Stdio::null());
        }
        if let Ok(c) = c.spawn() {
            return Ok(c);
        }
    }
    bail!("no sound program found. Install libpulse or alsa-utils")
}

fn loudspeaker() -> Result<Child> {
    start(
        &[
            ("pacat", &["--raw", "--rate=24000", "--channels=1", "--format=s16le", "--latency-msec=80", "--client-name=Amadeus"]),
            ("aplay", &["-q", "-t", "raw", "-r", "24000", "-c", "1", "-f", "S16_LE"]),
        ],
        true,
    )
}

fn microphone() -> Result<Child> {
    start(
        &[
            ("parec", &["--raw", "--rate=16000", "--channels=1", "--format=s16le", "--latency-msec=50", "--client-name=Amadeus"]),
            ("arecord", &["-q", "-t", "raw", "-r", "16000", "-c", "1", "-f", "S16_LE"]),
        ],
        false,
    )
}

#[derive(Debug, Clone)]
pub struct Line {
    pub text: String,
    pub how: String,
}

/// She talks on her own threads: one works out the next breath while the last one plays.
#[derive(Clone)]
pub struct Mouth {
    tx: Sender<(u64, Line)>,
    turn: Arc<AtomicU64>,
    done: Arc<AtomicU64>,
    asked: Arc<AtomicU64>,
    wave: Arc<Mutex<VecDeque<f32>>>,
    playing: Arc<Mutex<Option<Child>>>,
    pub trouble: Arc<Mutex<Option<String>>>,
}

impl Mouth {
    pub fn new(voice: String, threads: usize) -> Self {
        let (tx, rx) = channel::<(u64, Line)>();
        let m = Self {
            tx,
            turn: Arc::default(),
            done: Arc::default(),
            asked: Arc::default(),
            wave: Arc::default(),
            playing: Arc::default(),
            trouble: Arc::default(),
        };
        let me = m.clone();
        std::thread::spawn(move || {
            if let Err(e) = me.work(&voice, threads, &rx) {
                *me.trouble.lock().unwrap() = Some(format!("{e:#}"));
            }
        });
        m
    }

    pub fn say(&self, l: Line) {
        self.asked.fetch_add(1, SeqCst);
        self.tx.send((self.turn.load(SeqCst), l)).ok();
    }

    pub fn talking(&self) -> bool {
        self.trouble.lock().unwrap().is_none() && self.done.load(SeqCst) < self.asked.load(SeqCst)
    }

    /// Cut her off. True if she was in the middle of something.
    pub fn hush(&self) -> bool {
        let was = self.talking();
        self.turn.fetch_add(1, SeqCst);
        if let Some(c) = self.playing.lock().unwrap().as_mut() {
            c.kill().ok();
        }
        self.wave.lock().unwrap().clear();
        was
    }

    /// How loud she has been over the last moments, newest last.
    pub fn wave(&self) -> Vec<f32> {
        self.wave.lock().unwrap().iter().copied().collect()
    }

    fn work(&self, voice: &str, threads: usize, rx: &Receiver<(u64, Line)>) -> Result<()> {
        let mut s = Speaker::open(&speech::folder(), voice, threads)?;
        let (ready, next) = sync_channel::<(u64, Option<Vec<f32>>)>(4);
        let me = self.clone();
        std::thread::spawn(move || {
            for (turn, audio) in next {
                match audio {
                    Some(a) => {
                        if let Err(e) = me.play(turn, &a) {
                            *me.trouble.lock().unwrap() = Some(format!("{e:#}"));
                        }
                    }
                    None => {
                        me.finish(turn);
                        me.done.fetch_add(1, SeqCst);
                    }
                }
            }
        });
        for (turn, line) in rx {
            for b in breaths(&line.text) {
                if self.turn.load(SeqCst) != turn {
                    break;
                }
                ready.send((turn, Some(s.say(&b, &line.how)?)))?;
            }
            ready.send((turn, None))?;
        }
        Ok(())
    }

    fn play(&self, turn: u64, audio: &[f32]) -> Result<()> {
        if self.turn.load(SeqCst) != turn {
            return Ok(());
        }
        let mut pipe = {
            let mut p = self.playing.lock().unwrap();
            if p.as_mut().is_none_or(|c| c.stdin.is_none() || c.try_wait().is_ok_and(|x| x.is_some())) {
                *p = Some(loudspeaker()?);
            }
            p.as_mut().and_then(|c| c.stdin.take()).context("the sound program has no input")?
        };
        // The pipe holds more than a second, so the wave keeps its own time.
        let began = Instant::now();
        for (i, bar) in audio.chunks(BAR).enumerate() {
            let due = Duration::from_secs_f64((i * BAR) as f64 / f64::from(RATE));
            if let Some(early) = due.checked_sub(began.elapsed() + Duration::from_millis(120)) {
                std::thread::sleep(early);
            }
            if self.turn.load(SeqCst) != turn || pipe.write_all(&speech::pcm(bar)).is_err() {
                return Ok(());
            }
            let loud = (bar.iter().map(|x| x * x).sum::<f32>() / bar.len() as f32).sqrt();
            let mut w = self.wave.lock().unwrap();
            w.push_back(loud);
            if w.len() > 240 {
                w.pop_front();
            }
        }
        if let Some(c) = self.playing.lock().unwrap().as_mut() {
            c.stdin = Some(pipe);
        }
        Ok(())
    }

    /// Let the last sound out before calling it finished.
    fn finish(&self, turn: u64) {
        let Some(mut c) = self.playing.lock().unwrap().take() else { return };
        c.stdin.take();
        while c.try_wait().is_ok_and(|x| x.is_none()) {
            if self.turn.load(SeqCst) != turn {
                c.kill().ok();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.wave.lock().unwrap().clear();
    }
}

/// Listen until the person has said something and gone quiet, or until `stop` says so.
/// Returns sound at 16 kHz, or nothing if nobody spoke.
pub fn listen(stop: &dyn Fn() -> bool) -> Result<Option<Vec<f32>>> {
    let mut c = microphone()?;
    let mut pipe = c.stdout.take().context("the microphone program has no output")?;
    let mut ear = Ear::default();
    let mut buf = vec![0_u8; ears::RATE as usize / 50 * 2];
    while !stop() && pipe.read_exact(&mut buf).is_ok() {
        if ear.feed(&ears::samples(&buf)) {
            break;
        }
    }
    c.kill().ok();
    c.wait().ok();
    Ok(ear.heard())
}

/// Tells speech from the noise of the room, 20 milliseconds at a time.
#[derive(Default)]
struct Ear {
    audio: Vec<f32>,
    room: f32,
    spoke: usize,
    quiet: usize,
    first: Option<usize>,
}

impl Ear {
    /// True once they've finished talking.
    fn feed(&mut self, x: &[f32]) -> bool {
        let loud = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        if self.audio.is_empty() {
            self.room = loud.min(0.02);
        }
        let voice = loud > (self.room * 3.0).max(0.006);
        if voice {
            self.spoke += 1;
            self.quiet = 0;
        } else {
            self.room = self.room * 0.95 + loud * 0.05;
            self.quiet += 1;
            if self.spoke < 8 {
                self.spoke = 0;
            }
        }
        if self.spoke == 8 && self.first.is_none() {
            self.first = Some(self.audio.len().saturating_sub(ears::RATE as usize / 2));
        }
        self.audio.extend(x);
        let long = self.audio.len() > ears::RATE as usize * 60;
        long || (self.first.is_some() && self.quiet > 50)
    }

    fn heard(mut self) -> Option<Vec<f32>> {
        let from = self.first?;
        Some(self.audio.split_off(from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_waits_for_speech_and_stops_after_it() {
        let hum = |n: usize, loud: f32| (0..n).map(|i| (i as f32 * 0.3).sin() * loud).collect::<Vec<_>>();
        let mut e = Ear::default();
        let feed = |e: &mut Ear, secs: f32, loud: f32| hum((secs * 16_000.0) as usize, loud).chunks(320).any(|c| e.feed(c));
        assert!(!feed(&mut e, 3.0, 0.002), "a quiet room isn't speech");
        assert!(!feed(&mut e, 0.06, 0.3), "nor is a click");
        assert!(!feed(&mut e, 1.0, 0.002));
        assert!(!feed(&mut e, 1.5, 0.2));
        assert!(!feed(&mut e, 0.5, 0.002), "a pause isn't the end");
        assert!(!feed(&mut e, 1.0, 0.2));
        assert!(feed(&mut e, 1.5, 0.002));
        let n = e.heard().unwrap().len() as f32 / 16_000.0;
        assert!((3.5..5.0).contains(&n), "{n}");
        assert!(Ear::default().heard().is_none());
    }
}
