//! llama.cpp's `llama-server`, through its OpenAI-style endpoint. Amadeus starts and stops
//! it by itself, unless the settings give the address of one that's already running.

use super::*;
use crate::config::ModelConfig;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

const PORT: u16 = 18405;

/// The server we started, if any.
static CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Free the memory. After a crash the server is left behind, frees most of its memory once
/// idle, and is picked up again by the next start.
pub fn stop() {
    if let Some(mut c) = CHILD.lock().ok().and_then(|mut c| c.take()) {
        c.kill().ok();
        c.wait().ok();
    }
}

/// Process id of the server we started.
pub fn pid() -> Option<u32> {
    CHILD.lock().ok()?.as_ref().map(Child::id)
}

pub struct LlamaCpp {
    url: String,
    /// The model file to serve. None if someone else runs the server.
    file: Option<PathBuf>,
    /// Where to get it: `owner/repo/file.gguf` on Hugging Face.
    source: String,
    context: u32,
    args: Vec<String>,
}

impl LlamaCpp {
    pub fn new(cfg: &ModelConfig) -> Self {
        let local = PathBuf::from(&cfg.name);
        let file =
            if local.is_absolute() { local } else { crate::config::data().join("models").join(local.file_name().unwrap_or_default()) };
        Self {
            url: cfg.url_or(&format!("http://127.0.0.1:{PORT}")),
            file: cfg.url.is_empty().then_some(file),
            source: cfg.name.clone(),
            context: cfg.context,
            args: cfg.args.clone(),
        }
    }

    fn serving(&self) -> Option<String> {
        let v: Value = agent(Duration::from_secs(3)).get(format!("{}/v1/models", self.url)).call().ok()?.body_mut().read_json().ok()?;
        Some(v["data"][0]["id"].as_str()?.rsplit('/').next()?.trim_end_matches(".gguf").to_string())
    }

    fn healthy(&self) -> Option<bool> {
        Some(agent(Duration::from_secs(5)).get(format!("{}/health", self.url)).call().ok()?.status().is_success())
    }

    fn start(&self, file: &std::path::Path) -> Result<()> {
        std::fs::create_dir_all(crate::config::data())?;
        let log = crate::config::data().join("llama-server.log");
        let out = std::fs::File::create(&log)?;
        let port = PORT.to_string();
        let context = self.context.to_string();
        // Three slots: how she talks, how she thinks and everything else each keep their
        // long prompt in memory, instead of taking turns to read it again.
        let fixed = ["--host", "127.0.0.1", "--port", &port, "-c", &context, "-np", "3", "--kv-unified", "--jinja", "--cache-ram", "0"];
        let mut c = Command::new("llama-server");
        c.arg("-m").arg(file).args(fixed).args(["--sleep-idle-seconds", "900"]).args(&self.args);
        c.stdin(Stdio::null()).stdout(out.try_clone()?).stderr(out);
        // Its own process group, so Ctrl-C in the terminal doesn't reach it.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        let child =
            c.spawn().map_err(|_| anyhow::anyhow!("llama-server isn't installed. On CachyOS: sudo pacman -S llama-cpp ggml-cuda"))?;
        *CHILD.lock().unwrap() = Some(child);
        eprintln!("Waking her up. Loading {:.1} GB takes a moment.", std::fs::metadata(file)?.len() as f64 / 1e9);
        let began = Instant::now();
        loop {
            if self.healthy() == Some(true) {
                return Ok(());
            }
            let gone = CHILD.lock().unwrap().as_mut().and_then(|c| c.try_wait().ok().flatten());
            if gone.is_some() || began.elapsed() > Duration::from_secs(900) {
                stop();
                let text = std::fs::read_to_string(&log).unwrap_or_default();
                let tail: Vec<_> = text.lines().rev().take(5).collect();
                let tail: Vec<_> = tail.into_iter().rev().collect();
                bail!("llama-server didn't start. The end of {}:\n{}", log.display(), tail.join("\n"));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

impl Model for LlamaCpp {
    fn name(&self) -> String {
        match &self.file {
            Some(f) => f.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            None => self.serving().unwrap_or_else(|| "llama.cpp".into()),
        }
    }

    fn ready(&self) -> Result<()> {
        let Some(file) = &self.file else {
            return match self.healthy() {
                Some(true) => Ok(()),
                Some(false) => bail!("llama-server at {} is still loading its model", self.url),
                None => bail!("nothing answers at {}. Leave `url` out of the settings to let Amadeus start it", self.url),
            };
        };
        if self.healthy().is_some() {
            if self.serving().is_some_and(|m| m != self.name()) {
                bail!("a llama-server with another model is still running. Stop it with: pkill llama-server");
            }
            let began = Instant::now();
            while self.healthy() != Some(true) && began.elapsed() < Duration::from_secs(900) {
                std::thread::sleep(Duration::from_millis(300));
            }
            return Ok(());
        }
        if !file.exists() {
            bail!("the model isn't downloaded yet. Fetch it with: amadeus setup");
        }
        self.start(file)
    }

    fn install(&self, _progress: &mut dyn FnMut(&str)) -> Result<()> {
        let Some(file) = &self.file else { bail!("the server at {} brings its own model", self.url) };
        let Some((repo, name)) = self.source.rsplit_once('/').filter(|(r, _)| r.matches('/').count() == 1 && !r.starts_with('/')) else {
            bail!("{} doesn't exist", file.display());
        };
        std::fs::create_dir_all(file.parent().unwrap())?;
        let part = file.with_extension("part");
        // curl is part of every CachyOS install, shows its own progress and picks up where it
        // stopped if the connection drops.
        let ok = Command::new("curl")
            .args(["-fL", "-C", "-", "--retry", "5", "--progress-bar", "-o"])
            .arg(&part)
            .arg(format!("https://huggingface.co/{repo}/resolve/main/{name}"))
            .status()?
            .success();
        if !ok {
            bail!("the download stopped. Run `amadeus setup` again to carry on where it left off");
        }
        Ok(std::fs::rename(part, file)?)
    }

    fn chat(&self, ask: &Ask, on: OnText) -> Result<String> {
        let mut body = json!({
            "messages": wire(&ask.messages),
            "temperature": ask.temperature,
            "top_p": 1.0,
            "min_p": 0.1,
            "max_tokens": ask.max_tokens,
            "stream": true,
            "cache_prompt": true,
            "id_slot": ask.lane as u8,
            "chat_template_kwargs": {"enable_thinking": false},
            // The smaller Gemma sometimes thinks anyway, out of sight, until it runs out of room.
            "thinking_budget_tokens": 0,
        });
        if let Some(s) = &ask.schema {
            body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": "out", "strict": true, "schema": s}});
        }
        let mut out = String::new();
        for line in post(&format!("{}/v1/chat/completions", self.url), &body)?.lines() {
            let line = line?;
            let Some(data) = line.strip_prefix("data:") else { continue };
            if data.trim() == "[DONE]" {
                break;
            }
            let v: Value = serde_json::from_str(data)?;
            if let Some(e) = v.get("error") {
                bail!("llama-server: {e}");
            }
            if let Some(t) = v["choices"][0]["delta"]["content"].as_str() {
                out.push_str(t);
                if !on(t) {
                    break;
                }
            }
        }
        Ok(out)
    }
}
