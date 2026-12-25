//! Ollama's native chat endpoint.

use super::*;
use crate::config::ModelConfig;

pub struct Ollama {
    url: String,
    model: String,
    context: u32,
}

impl Ollama {
    pub fn new(cfg: &ModelConfig) -> Self {
        Self { url: cfg.url_or("http://127.0.0.1:11434"), model: cfg.name.clone(), context: cfg.context }
    }
}

impl Model for Ollama {
    fn name(&self) -> String {
        self.model.rsplit('/').next().unwrap_or(&self.model).to_string()
    }

    fn ready(&self) -> Result<()> {
        let up = agent(Duration::from_secs(5)).get(format!("{}/api/version", self.url)).call();
        if up.is_err() {
            bail!("Ollama isn't running at {}. Start it with: sudo systemctl enable --now ollama", self.url);
        }
        let r = agent(Duration::from_secs(10))
            .post(format!("{}/api/show", self.url)).send_json(json!({"model": self.model}))?;
        if !r.status().is_success() {
            bail!("Ollama doesn't have {} yet. Fetch it with: amadeus setup", self.model);
        }
        Ok(())
    }

    fn chat(&self, ask: &Ask, on: OnText) -> Result<String> {
        let mut body = json!({
            "model": self.model,
            "messages": wire(&ask.messages),
            "stream": true,
            "think": false,
            "keep_alive": "30m",
            "options": {
                "temperature": ask.temperature, "top_p": 0.95, "min_p": 0.05,
                "num_predict": ask.max_tokens, "num_ctx": self.context,
            },
        });
        if let Some(s) = &ask.schema {
            body["format"] = s.clone();
        }
        let mut out = String::new();
        for line in post(&format!("{}/api/chat", self.url), &body)?.lines() {
            let v: Value = serde_json::from_str(&line?)?;
            if let Some(e) = v["error"].as_str() {
                bail!("Ollama: {e}");
            }
            let t = v["message"]["content"].as_str().unwrap_or("");
            out.push_str(t);
            if (!t.is_empty() && !on(t)) || v["done"] == true {
                break;
            }
        }
        Ok(out)
    }

    fn install(&self, progress: &mut dyn FnMut(&str)) -> Result<()> {
        for line in post(&format!("{}/api/pull", self.url), &json!({"model": self.model}))?.lines() {
            let v: Value = serde_json::from_str(&line?)?;
            if let Some(e) = v["error"].as_str() {
                bail!("Ollama: {e}");
            }
            let status = v["status"].as_str().unwrap_or("");
            match (v["completed"].as_f64(), v["total"].as_f64()) {
                (Some(c), Some(t)) if t > 0.0 => progress(&format!("{status} {:.0}% of {:.1} GB", 100.0 * c / t, t / 1e9)),
                _ => progress(status),
            }
        }
        Ok(())
    }
}
