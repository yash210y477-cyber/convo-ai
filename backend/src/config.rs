use std::env;

fn env_port(name: &str) -> Option<u16> {
    env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
}

#[derive(Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub cloud_api_key: String,
    pub cloud_base_url: String,
    pub cloud_model: String,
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
        Self {
            host,
            port,
            cloud_api_key: env::var("CLOUD_API_KEY").unwrap_or_default(),
            cloud_base_url: env::var("CLOUD_BASE_URL")
                .unwrap_or_else(|_| "https://api.openai.com/v1".to_string()),
            cloud_model: env::var("CLOUD_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string()),
            ollama_url: env::var("OLLAMA_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:11434".to_string()),
            ollama_model: env::var("OLLAMA_MODEL").unwrap_or_else(|_| "qwen2.5:3b".to_string()),
        }
    }

    pub fn cloud_ready(&self) -> bool {
        !self.cloud_api_key.trim().is_empty()
    }
}
