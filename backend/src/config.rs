use std::env;

fn env_port(name: &str) -> Option<u16> {
    env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
}

fn parse_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

// Default free OpenRouter models. They take the JSON response format.
const OPENROUTER_FALLBACKS: [&str; 3] = [
    "google/gemma-4-31b-it:free",
    "z-ai/glm-5.3:free",
    "particle-ai/particle-1:free",
];

// Ordered model list. The backend tries each model in turn.
fn model_list(base_url: &str, primary: &str) -> Vec<String> {
    let mut models: Vec<String> = Vec::new();

    let full = env::var("CLOUD_MODELS")
        .map(|v| parse_list(&v))
        .unwrap_or_default();
    let fallbacks = env::var("CLOUD_FALLBACK_MODELS")
        .map(|v| parse_list(&v))
        .unwrap_or_default();

    let mut add = |m: &str| {
        let m = m.trim();
        if !m.is_empty() && !models.iter().any(|x| x == m) {
            models.push(m.to_string());
        }
    };

    if !full.is_empty() {
        for m in &full {
            add(m);
        }
    } else {
        add(primary);
        for m in &fallbacks {
            add(m);
        }
        if fallbacks.is_empty() && base_url.contains("openrouter.ai") {
            for m in OPENROUTER_FALLBACKS {
                add(m);
            }
        }
    }

    if models.is_empty() {
        models.push(primary.to_string());
    }
    models
}

#[derive(Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub cloud_api_key: String,
    pub cloud_base_url: String,
    pub cloud_model: String,
    pub cloud_models: Vec<String>,
    pub ollama_url: String,
    pub ollama_model: String,
}

impl Config {
    pub fn from_env() -> Self {
        // Render sets PORT and needs the server on 0.0.0.0.
        // On a local PC, CONVO_PORT is used and the server stays on 127.0.0.1.
        let render_port = env_port("PORT");
        let port = env_port("CONVO_PORT").or(render_port).unwrap_or(8787);
        let host = env::var("CONVO_HOST")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| {
                if render_port.is_some() {
                    "0.0.0.0".to_string()
                } else {
                    "127.0.0.1".to_string()
                }
            });
        let cloud_base_url =
            env::var("CLOUD_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
        let cloud_model = env::var("CLOUD_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string());
        let cloud_models = model_list(&cloud_base_url, &cloud_model);
        Self {
            host,
            port,
            cloud_api_key: env::var("CLOUD_API_KEY").unwrap_or_default(),
            cloud_base_url,
            cloud_model,
            cloud_models,
            ollama_url: env::var("OLLAMA_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string()),
            ollama_model: env::var("OLLAMA_MODEL").unwrap_or_else(|_| "qwen2.5:3b".to_string()),
        }
    }

    pub fn cloud_ready(&self) -> bool {
        !self.cloud_api_key.trim().is_empty()
    }
}
