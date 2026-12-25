//! llama.cpp's `llama-server`, through its OpenAI-style endpoint.

use super::*;
use crate::config::ModelConfig;

pub struct LlamaCpp {
    url: String,
}

impl LlamaCpp {
    pub fn new(cfg: &ModelConfig) -> Self {
        Self { url: cfg.url_or("http://127.0.0.1:8080") }
    }
}

impl Model for LlamaCpp {
    fn name(&self) -> String {
        let get = || -> Option<String> {
            let v: Value = agent(Duration::from_secs(2))
                .get(format!("{}/v1/models", self.url)).call().ok()?.body_mut().read_json().ok()?;
            Some(v["data"][0]["id"].as_str()?.rsplit('/').next()?.trim_end_matches(".gguf").to_string())
        };
        get().unwrap_or_else(|| "llama.cpp".into())
    }

    fn ready(&self) -> Result<()> {
        match agent(Duration::from_secs(5)).get(format!("{}/health", self.url)).call() {
            Ok(r) if r.status().is_success() => Ok(()),
            Ok(_) => bail!("llama-server at {} is still loading its model", self.url),
            Err(_) => bail!("nothing answers at {}. Start it with: llama-server -m model.gguf --jinja --port 8080", self.url),
        }
    }

    fn chat(&self, ask: &Ask, on: OnText) -> Result<String> {
        let mut body = json!({
            "messages": wire(&ask.messages),
            "temperature": ask.temperature,
            "top_p": 0.95,
            "min_p": 0.05,
            "max_tokens": ask.max_tokens,
            "stream": true,
            "cache_prompt": true,
            "chat_template_kwargs": {"enable_thinking": false},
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
