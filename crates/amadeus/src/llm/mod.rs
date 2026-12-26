//! The swappable model. Anything that can chat and obey a JSON schema fits this trait.

mod llamacpp;
mod ollama;

use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::sync::Arc;
use std::time::Duration;

pub use llamacpp::{LlamaCpp, pid, stop};
pub use ollama::Ollama;

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub role: &'static str,
    pub text: String,
}

impl Msg {
    pub fn system(t: impl Into<String>) -> Self {
        Self { role: "system", text: t.into() }
    }
    pub fn user(t: impl Into<String>) -> Self {
        Self { role: "user", text: t.into() }
    }
    pub fn her(t: impl Into<String>) -> Self {
        Self { role: "assistant", text: t.into() }
    }
}

#[derive(Debug, Clone)]
pub struct Ask {
    pub messages: Vec<Msg>,
    pub temperature: f64,
    pub max_tokens: u32,
    /// Constrain the output to this JSON schema.
    pub schema: Option<Value>,
    /// Which cached prompt this one continues.
    pub lane: Lane,
}

/// Each kind of prompt starts the same way every time. Kept apart, a server can remember
/// all of them at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lane {
    Voice,
    Thought,
    Other,
}

/// Called with each piece of text. Return false to stop generating.
pub type OnText<'a> = &'a mut dyn FnMut(&str) -> bool;

pub trait Model: Send + Sync {
    fn name(&self) -> String;
    /// Ready to answer? The error says what the person should do.
    fn ready(&self) -> Result<()>;
    fn chat(&self, ask: &Ask, on: OnText) -> Result<String>;
    /// Fetch the model if this backend can.
    fn install(&self, _progress: &mut dyn FnMut(&str)) -> Result<()> {
        bail!("this backend can't download models by itself")
    }
}

pub fn connect(cfg: &crate::config::ModelConfig) -> Result<Arc<dyn Model>> {
    Ok(match cfg.backend.as_str() {
        "ollama" => Arc::new(Ollama::new(cfg)),
        "llamacpp" => Arc::new(LlamaCpp::new(cfg)),
        other => bail!("unknown backend \"{other}\": use \"ollama\" or \"llamacpp\""),
    })
}

/// Ask for JSON. A cut-off answer needs more room. An empty one, at temperature 0, comes back
/// empty for ever, so later tries also get some chance.
pub fn ask_json(model: &dyn Model, ask: &Ask) -> Result<Value> {
    let mut last = String::new();
    for (more, heat) in [(1, 0.0), (2, 0.3), (2, 0.7), (2, 1.0)] {
        let a = Ask { max_tokens: ask.max_tokens * more, temperature: ask.temperature.max(heat), ..ask.clone() };
        last = model.chat(&a, &mut |_| true)?;
        if let Ok(v) = serde_json::from_str(last.trim()) {
            return Ok(v);
        }
    }
    bail!("the model returned broken JSON: {last}")
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .proxy(None) // the model is local
        .build()
        .into()
}

fn post(url: &str, body: &Value) -> Result<Box<dyn BufRead>> {
    let resp = agent(Duration::from_secs(1800)).post(url).send_json(body)?;
    let ok = resp.status().is_success();
    let code = resp.status();
    let mut reader = BufReader::new(resp.into_body().into_reader());
    if !ok {
        let mut s = String::new();
        reader.read_to_string(&mut s).ok();
        bail!("{url} answered {code}: {}", s.chars().take(300).collect::<String>());
    }
    Ok(Box::new(reader))
}

fn wire(messages: &[Msg]) -> Value {
    messages.iter().map(|m| json!({"role": m.role, "content": m.text})).collect()
}
