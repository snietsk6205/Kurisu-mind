//! Her voice. Irodori-TTS v4.1-Small-MF by Chihiro Arata (MIT), in the 8-bit ONNX build by
//! Ryoppi, on the processor so the graphics card stays free for her brain. The steps follow
//! the sampler in Aratako/Irodori-TTS.
//!
//! The voice itself is one of six designed from written descriptions. Nobody was recorded.

use crate::fetch;
use anyhow::{Context, Result, anyhow, bail};
use ort::environment::Environment;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use tokenizers::Tokenizer;
use unicode_normalization::UnicodeNormalization;

pub const RATE: u32 = 24_000;
/// With 4 steps the voice garbled 6 of 50 of her lines, with 8 only 1, and it's still well
/// ahead of real time.
const STEPS: usize = 8;
/// Numbers per frame, and frames per second.
const DIM: usize = 32;
const FPS: f32 = 25.0;
/// Long lines come out garbled, so she takes a breath before this many characters.
const BREATH: usize = 70;

const REPO: &str = "https://huggingface.co/Ryoppi/Irodori-TTS-v4.1-Small-MF-ONNX-int8/resolve/main";
const FILES: [(&str, &str); 7] = [
    ("tokenizer/tokenizer.json", "6a0734cf21c802169defaffe719bc2ef12bb9d0be37e54b61ed27aa89394723d"),
    ("text_encoder_int8.onnx", "1d1802b7ac4abbb8fac46a5086dab934f309020ec7cc6cf360099915943f6528"),
    ("duration.onnx", "b807f0e9a3e86bce4fd4324db6da2ded1627f6af3ed155b918e249f2fde50809"),
    ("context_kv.onnx", "e2a0851dab34612e1676a81316b6bc0de0ded6de27c78b8a740d6338c229adb3"),
    ("dit_step_int8.onnx", "b1364a5fa2012ce6556f251533772c854059bee44bdb14e2500a0d5771e0fb9b"),
    ("speaker_encoder.onnx", "ecfa3a47f0a5bde19a4fcdca46d27fe51da97fbf68897476dca313017931945f"),
    ("fast_decoder_24k.onnx", "19c6a76cdd82609d01db3b4cad61096c96bc39a7cd452c3608aa73539ff941f2"),
];

pub const VOICES: [(&str, &[u8]); 6] = [
    ("1-clear", include_bytes!("../assets/voices/1-clear.latent")),
    ("2-low", include_bytes!("../assets/voices/2-low.latent")),
    ("3-bright", include_bytes!("../assets/voices/3-bright.latent")),
    ("4-soft", include_bytes!("../assets/voices/4-soft.latent")),
    ("5-dry", include_bytes!("../assets/voices/5-dry.latent")),
    ("6-warm", include_bytes!("../assets/voices/6-warm.latent")),
];

pub fn folder() -> PathBuf {
    std::env::var_os("AMADEUS_SPEECH").map_or_else(|| crate::config::data().join("speech"), Into::into)
}

pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|(f, _)| dir.join(f).exists())
}

pub fn install(dir: &Path) -> Result<()> {
    FILES.iter().try_for_each(|(f, sha)| fetch::file(&format!("{REPO}/{f}"), &dir.join(f), sha))
}

struct Array {
    shape: Vec<i64>,
    data: Vec<f32>,
}

impl Array {
    fn new(shape: &[usize], data: Vec<f32>) -> Self {
        Self { shape: shape.iter().map(|n| *n as i64).collect(), data }
    }
    fn full(shape: &[usize], x: f32) -> Self {
        Self::new(shape, vec![x; shape.iter().product()])
    }
    fn value(&self) -> Result<DynValue> {
        Ok(Tensor::from_array((self.shape.clone(), self.data.clone()))?.into_dyn())
    }
}

type Inputs = Vec<(Cow<'static, str>, SessionInputValue<'static>)>;

fn inputs(list: &[(&'static str, &Array)]) -> Result<Inputs> {
    list.iter().map(|(n, a)| Ok((Cow::Borrowed(*n), a.value()?.into()))).collect()
}

fn run(s: &mut Session, name: &str, i: Inputs) -> Result<Array> {
    let out = s.run(i)?;
    let v = out.get(name).ok_or_else(|| anyhow!("the speech model has no output \"{name}\""))?;
    let (shape, data) = v.try_extract_tensor::<f32>()?;
    Ok(Array { shape: shape.to_vec(), data: data.to_vec() })
}

pub struct Speaker {
    tok: Tokenizer,
    encoder: Session,
    duration: Session,
    context: Session,
    step: Session,
    decoder: Session,
    who: (Array, Array),
    dice: Dice,
}

impl Speaker {
    pub fn open(dir: &Path, voice: &str, threads: usize) -> Result<Self> {
        if !installed(dir) {
            bail!("her voice isn't installed yet. Run `amadeus setup`");
        }
        let latent = VOICES
            .iter()
            .find(|v| v.0 == voice)
            .with_context(|| format!("there is no voice \"{voice}\". Pick one of {}", VOICES.map(|v| v.0).join(", ")))?;
        let env: Environment = ort::init().with_telemetry(false).build()?;
        let load = |f: &str| -> Result<Session> {
            let b = Session::builder(&env)?.with_intra_threads(threads).map_err(|e| anyhow!("{e}"))?;
            Ok(b.with_config_entry("session.intra_op.allow_spinning", "0").map_err(|e| anyhow!("{e}"))?.commit_from_file(dir.join(f))?)
        };
        let who = {
            let x: Vec<f32> = latent.1.as_chunks::<2>().0.iter().map(|b| half(u16::from_le_bytes(*b))).collect();
            let n = x.len() / DIM;
            let i = inputs(&[("ref_latent", &Array::new(&[1, n, DIM], x)), ("mask", &Array::full(&[1, n], 1.0))])?;
            let mut s = load("speaker_encoder.onnx")?;
            let out = s.run(i)?;
            let get = |n: &str| -> Result<Array> {
                let (shape, data) = out.get(n).context("speaker encoder")?.try_extract_tensor::<f32>()?;
                Ok(Array { shape: shape.to_vec(), data: data.to_vec() })
            };
            (get("speaker_state")?, get("speaker_mask")?)
        };
        Ok(Self {
            tok: tokenizers::from_file(dir.join("tokenizer/tokenizer.json")).map_err(|e| anyhow!("{e}"))?,
            encoder: load("text_encoder_int8.onnx")?,
            duration: load("duration.onnx")?,
            context: load("context_kv.onnx")?,
            step: load("dit_step_int8.onnx")?,
            decoder: load("fast_decoder_24k.onnx")?,
            who,
            dice: Dice(std::time::UNIX_EPOCH.elapsed().map_or(1, |d| d.as_nanos() as u64) | 1),
        })
    }

    pub fn seed(&mut self, n: u64) {
        self.dice = Dice(n | 1);
    }

    fn encode(&mut self, text: &str, state: &str) -> Result<(Array, usize)> {
        let mut ids: Vec<i64> = vec![1]; // <s>
        let plain = tokenizers::EncodeOptions::no_specials();
        let coded = self.tok.encode(text, &plain).wait().map_err(|e| anyhow!("{e}"))?;
        ids.extend(coded.iter().flat_map(|e| e.ids()).map(|t| i64::from(*t)));
        let n = ids.len();
        let mut i = inputs(&[("mask", &Array::full(&[1, n], 1.0))])?;
        i.push(("input_ids".into(), Tensor::from_array((vec![1_i64, n as i64], ids))?.into_dyn().into()));
        Ok((run(&mut self.encoder, state, i)?, n))
    }

    /// One breath of speech. `how` says in Japanese how it should sound.
    pub fn say(&mut self, text: &str, how: &str) -> Result<Vec<f32>> {
        let text = tidy(text);
        if !text.chars().any(char::is_alphanumeric) {
            return Ok(vec![]);
        }
        let (ts, tn) = self.encode(&text, "text_state")?;
        let (cs, cn) = self.encode(if how.is_empty() { "。" } else { how }, "caption_state")?;
        let (tm, cm) = (Array::full(&[1, tn], 1.0), Array::full(&[1, cn], if how.is_empty() { 0.0 } else { 1.0 }));
        let (ss, sm) = &self.who;
        let (one, styled) = (Array::full(&[1], 1.0), Array::full(&[1], if how.is_empty() { 0.0 } else { 1.0 }));
        let long = run(
            &mut self.duration,
            "log_frames",
            inputs(&[
                ("text_state", &ts),
                ("text_mask", &tm),
                ("speaker_state", ss),
                ("has_speaker", &one),
                ("caption_state", &cs),
                ("caption_mask", &cm),
                ("has_caption", &styled),
            ])?,
        )?;
        let frames = (long.data[0].exp_m1().round() as usize).clamp(8, 30 * FPS as usize);
        let kv = {
            let out = self.context.run(inputs(&[("text_state", &ts), ("speaker_state", ss), ("caption_state", &cs)])?)?;
            let mut kv = Vec::new();
            for (name, v) in out.iter() {
                let (shape, data) = v.try_extract_tensor::<f32>()?;
                kv.push((name.to_string(), Array { shape: shape.to_vec(), data: data.to_vec() }));
            }
            kv
        };
        let scales = Array::full(&[12], 1.0);
        let mut x = Array::new(&[1, frames, DIM], (0..frames * DIM).map(|_| self.dice.normal()).collect());
        for k in 0..STEPS {
            let (t, d) = (1.0 - k as f32 / STEPS as f32, 1.0 / STEPS as f32);
            let mut i = inputs(&[
                ("x_t", &x),
                ("t", &Array::full(&[1], t)),
                ("delta_t", &Array::full(&[1], d)),
                ("text_mask", &tm),
                ("speaker_mask", sm),
                ("caption_mask", &cm),
                ("speaker_kv_scales", &scales),
            ])?;
            for (n, a) in &kv {
                i.push((n.clone().into(), a.value()?.into()));
            }
            let v = run(&mut self.step, "v_pred", i)?;
            x.data.iter_mut().zip(v.data).for_each(|(x, v)| *x -= v * d);
        }
        let mut a = run(&mut self.decoder, "audio", inputs(&[("latent", &x)])?)?.data;
        let peak = a.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        if peak > 0.95 {
            a.iter_mut().for_each(|s| *s *= 0.95 / peak);
        }
        Ok(a)
    }

    /// Everything, joined up. The app plays it breath by breath instead.
    pub fn say_all(&mut self, text: &str, how: &str) -> Result<Vec<f32>> {
        let mut out = Vec::new();
        for b in breaths(text) {
            out.extend(self.say(&b, how)?);
        }
        Ok(out)
    }
}

/// The spelling the model was trained on.
/// Names the voice reads wrongly from their characters, by sound.
pub fn names(s: &str) -> String {
    [
        ("牧瀬", "まきせ"),
        ("紅莉栖", "クリス"),
        ("岡部", "おかべ"),
        ("倫太郎", "りんたろう"),
        ("椎名", "しいな"),
        ("橋田", "はしだ"),
        ("比屋定", "ひやじょう"),
        ("真帆", "まほ"),
        ("漆原", "うるしばら"),
        ("天王寺", "てんのうじ"),
        ("桐生", "きりゅう"),
        ("萌郁", "もえか"),
        ("阿万音", "あまね"),
        ("鈴羽", "すずは"),
        ("秋葉原", "あきはばら"),
        ("世界線", "せかいせん"),
    ]
    .iter()
    .fold(s.to_string(), |s, (a, b)| s.replace(a, b))
}

fn tidy(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| !"▼♀♂《》≪≫①②③④⑤⑥「」『』\"*".contains(*c))
        .map(|c| match c {
            '～' | '〜' => 'ー',
            '\n' | '\t' => ' ',
            c => c,
        })
        .collect();
    let s: String = names(s.trim()).nfkc().collect();
    s.replace("...", "…").replace("..", "…")
}

/// Split where she'd breathe: after a sentence, or at a comma if the sentence is long.
pub fn breaths(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut now = String::new();
    let mut chars = text.trim().chars().peekable();
    while let Some(c) = chars.next() {
        now.push(c);
        let n = now.chars().count();
        let closed = chars.peek().is_none_or(|c| !"。！？!?…」』".contains(*c));
        if ("。！？!?\n".contains(c) && closed && n > 6) || ("、,".contains(c) && n > BREATH / 2 + 10) || n >= BREATH {
            out.push(std::mem::take(&mut now));
        }
    }
    out.push(now);
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Sixteen-bit WAV.
pub fn wav(audio: &[f32]) -> Vec<u8> {
    let n = audio.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16_u32.to_le_bytes());
    b.extend(1_u16.to_le_bytes());
    b.extend(1_u16.to_le_bytes());
    b.extend(RATE.to_le_bytes());
    b.extend((RATE * 2).to_le_bytes());
    b.extend(2_u16.to_le_bytes());
    b.extend(16_u16.to_le_bytes());
    b.extend(b"data");
    b.extend(n.to_le_bytes());
    b.extend(pcm(audio));
    b
}

pub fn pcm(audio: &[f32]) -> Vec<u8> {
    audio.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect()
}

fn half(b: u16) -> f32 {
    let (sign, exp, frac) = (if b >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(b >> 10 & 31), f32::from(b & 1023));
    sign * if exp == 0 { frac * 2.0_f32.powi(-24) } else { (1.0 + frac / 1024.0) * 2.0_f32.powi(exp - 15) }
}

/// Small random numbers that don't repeat. No secrets depend on them.
struct Dice(u64);

impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 + 0.5) / 16_777_216.0
    }
    fn normal(&mut self) -> f32 {
        (-2.0 * self.unit().ln()).sqrt() * (std::f32::consts::TAU * self.unit()).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn she_breathes_between_sentences_and_loses_nothing() {
        let t = "その論文、結論は面白いけれど、対照群が足りないと思います。本気ですか？！冗談ですよね。";
        let b = breaths(t);
        assert_eq!(b.concat(), t);
        assert_eq!(b.len(), 3, "{b:?}");
        let long = "あ".repeat(300);
        assert!(breaths(&long).iter().all(|b| b.chars().count() <= BREATH));
        assert_eq!(breaths(&long).concat(), long);
        assert!(breaths("  ").is_empty());
    }

    #[test]
    fn the_noise_is_normal_and_the_voices_are_whole() {
        let mut d = Dice(42);
        let x: Vec<f32> = (0..50_000).map(|_| d.normal()).collect();
        let mean = x.iter().sum::<f32>() / x.len() as f32;
        let var = x.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / x.len() as f32;
        assert!(mean.abs() < 0.02 && (var - 1.0).abs() < 0.03, "{mean} {var}");
        assert!((half(0x3C00) - 1.0).abs() < 1e-6 && (half(0xC000) + 2.0).abs() < 1e-6);
        assert!(VOICES.iter().all(|v| !v.1.is_empty() && v.1.len() % (DIM * 2) == 0));
    }

    #[test]
    fn a_wav_file_is_well_formed() {
        let w = wav(&[0.0, 1.0, -1.0]);
        assert_eq!((w.len(), &w[..4], &w[40..44]), (50, &b"RIFF"[..], &6_u32.to_le_bytes()[..]));
    }
}
