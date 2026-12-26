//! What she hears. Whisper by OpenAI, through whisper.cpp, on this computer only.

use crate::fetch;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

/// Samples per second Whisper listens at.
pub const RATE: u32 = 16_000;
const URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
const SMALL: (&str, &str) = ("ggml-small-q5_1.bin", "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb");
const LARGE: (&str, &str) = ("ggml-large-v3-turbo-q5_0.bin", "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2");

fn pick(size: &str) -> (&'static str, &'static str) {
    if size == "large" { LARGE } else { SMALL }
}

pub fn file(size: &str) -> PathBuf {
    std::env::var_os("AMADEUS_EARS").map_or_else(|| crate::config::data().join("speech").join(pick(size).0), Into::into)
}

pub fn install(size: &str) -> Result<()> {
    fetch::file(&format!("{URL}/{}", pick(size).0), &file(size), pick(size).1)
}

pub struct Ears {
    state: WhisperState,
    threads: i32,
}

impl Ears {
    pub fn open(file: &Path, threads: i32) -> Result<Self> {
        if !file.exists() {
            bail!("her hearing isn't installed yet. Run `amadeus setup`");
        }
        whisper_rs::install_logging_hooks();
        let c = WhisperContext::new_with_params(file, WhisperContextParameters::default())?;
        Ok(Self { state: c.create_state()?, threads })
    }

    /// Speech at 16 kHz in, words out. Without a language, Whisper works it out.
    pub fn write_down(&mut self, audio: &[f32], language: Option<&str>) -> Result<String> {
        // It normally works through 30 seconds however little was said. 50 steps are a second.
        // With less room it's many times faster, but sometimes goes on past the end and says
        // things again. Then it gets the full 30 seconds.
        let steps = audio.len() * 50 / RATE as usize + 200;
        if steps < 1500 {
            let quick = self.attempt(audio, language, steps as i32)?;
            if !echoes(&quick) {
                return Ok(quick);
            }
        }
        let slow = self.attempt(audio, language, 0)?;
        Ok(once(unstuck(&slow)).to_string())
    }

    fn attempt(&mut self, audio: &[f32], language: Option<&str>, steps: i32) -> Result<String> {
        // Whisper needs at least a second.
        let mut a = audio.to_vec();
        a.resize(a.len().max(RATE as usize * 5 / 4), 0.0);
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(self.threads);
        p.set_language(Some(language.unwrap_or("auto")));
        p.set_no_context(true);
        p.set_audio_ctx(steps);
        p.set_suppress_nst(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        self.state.full(p, &a)?;
        let mut s = String::new();
        for seg in self.state.as_iter() {
            // Silence makes Whisper invent subtitles credits, so doubtful parts are left out.
            let begins = seg.start_timestamp() as usize * RATE as usize / 100;
            if seg.no_speech_probability() < 0.6 && begins < audio.len() {
                s.push_str(&seg.to_str_lossy()?);
            }
        }
        Ok(s.trim().to_string())
    }
}

/// Does it end with something that was already there, eight letters or more?
fn echoes(s: &str) -> bool {
    let c: Vec<char> = s.chars().filter(|c| c.is_alphanumeric()).collect();
    let n = c.len();
    n >= 16 && c[..n - 8].windows(8).any(|w| w == &c[n - 8..])
}

/// Whisper can get stuck and write the same sentence over and over until its time is up.
/// Nobody says one three times running, so it's kept once, and what comes after a stuck
/// stretch is made up as well.
fn unstuck(s: &str) -> &str {
    let at: Vec<usize> = s.char_indices().map(|c| c.0).chain([s.len()]).collect();
    let n = at.len() - 1;
    for from in 0..n {
        for len in 10..=(n - from) / 3 {
            let part = |k: usize| &s[at[from + k * len]..at[from + (k + 1) * len]];
            if part(0) == part(1) && part(1) == part(2) {
                return s[..at[from + len]].trim();
            }
        }
    }
    s
}

/// A whole sentence heard twice in a row, letter for letter, was said once.
fn once(s: &str) -> &str {
    let half = s.len() / 2;
    let twice = s.is_char_boundary(half) && s.chars().count() >= 16 && s[..half].trim() == s[half..].trim();
    if twice { s[..half].trim() } else { s }
}

/// A 16-bit mono WAV file at any speed, changed to 16 kHz.
pub fn read_wav(b: &[u8]) -> Result<Vec<f32>> {
    let num = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    if b.get(..4) != Some(b"RIFF") || num(20) != Some(0x0001_0001) {
        bail!("only plain mono WAV files work");
    }
    let rate = num(24).context("cut short")?;
    let at = b.windows(4).position(|w| w == b"data").context("no sound in it")? + 8;
    Ok(slow_down(&samples(&b[at..]), rate))
}

pub fn samples(pcm: &[u8]) -> Vec<f32> {
    pcm.as_chunks::<2>().0.iter().map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0).collect()
}

/// To 16 kHz: each new sample is the average of the stretch it stands for.
fn slow_down(x: &[f32], rate: u32) -> Vec<f32> {
    let step = f64::from(rate) / f64::from(RATE);
    let n = (x.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let a = (i as f64 * step) as usize;
            let b = (((i + 1) as f64 * step).ceil() as usize).clamp(a + 1, x.len());
            x[a..b].iter().sum::<f32>() / (b - a) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_echo_is_not_a_second_sentence() {
        assert_eq!(once("17×23は391です。17×23は391です。"), "17×23は391です。");
        assert_eq!(once("I told you already. I told you already."), "I told you already.");
        assert_eq!(once("no no"), "no no");
        assert!(echoes("ちっ、いいですよ。明日考えましょう。いいですよ。明日考えましょう。"));
        assert!(!echoes("I know what you mean, and I still think you're wrong."));
        assert_eq!(once("I know what you mean."), "I know what you mean.");
        assert_eq!(
            unstuck("月は遠いです。常に近づいたり遠ざかったり。常に近づいたり遠ざかったり。常に近づいたり遠ざかったり。ご視聴"),
            "月は遠いです。常に近づいたり遠ざかったり。"
        );
        assert_eq!(unstuck("no, no, no, no, no"), "no, no, no, no, no");
        assert_eq!(unstuck("Read it again. Read it again."), "Read it again. Read it again.");
    }

    #[test]
    fn her_own_wav_files_can_be_read_back() {
        let a: Vec<f32> = (0..24_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let b = read_wav(&crate::speech::wav(&a)).unwrap();
        assert_eq!(b.len(), 16_000);
        assert!((b.iter().fold(0.0_f32, |m, s| m.max(*s)) - 0.5).abs() < 0.02);
        assert!(read_wav(b"not a wav").is_err());
    }
}
