use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::Config;
use crate::models::{ApiError, RawSuggestion, Suggestion};
use crate::prompts;

// One cloud model gets this much time. After that, the backend tries the next model.
const CLOUD_MODEL_TIMEOUT: Duration = Duration::from_secs(25);

/// Ask the selected AI provider for suggestions.
/// Provider: "auto" (default), "cloud" or "local".
pub async fn generate(
    client: &Client,
    local_client: &Client,
    config: &Config,
    text: &str,
    tone: &str,
    provider: &str,
) -> Result<Suggestion, ApiError> {
    match provider.trim().to_lowercase().as_str() {
        "cloud" => cloud(client, config, text, tone).await,
        "local" => local(local_client, config, text, tone).await,
        "auto" | "" => {
            let mut errors: Vec<String> = Vec::new();

            if config.cloud_ready() {
                match cloud(client, config, text, tone).await {
                    Ok(s) => return Ok(s),
                    Err(e) => errors.push(format!("cloud: {}", e.message)),
                }
            } else {
                errors.push("cloud: CLOUD_API_KEY is not set".to_string());
            }

            match local(local_client, config, text, tone).await {
                Ok(s) => Ok(s),
                Err(e) => {
                    errors.push(format!("local: {}", e.message));
                    Err(ApiError::service_unavailable(format!(
                        "No AI provider is available ({}). Start Ollama or set CLOUD_API_KEY in backend/.env.",
                        errors.join("; ")
                    )))
                }
            }
        }
        other => Err(ApiError::bad_request(format!(
            "Unknown provider '{other}'. Use auto, cloud or local."
        ))),
    }
}

// Try each cloud model in order. If one fails (rate limit, error or timeout),
// try the next one. Return the first good answer.
async fn cloud(
    client: &Client,
    config: &Config,
    text: &str,
    tone: &str,
) -> Result<Suggestion, ApiError> {
    if !config.cloud_ready() {
        return Err(ApiError::bad_request(
            "CLOUD_API_KEY is not set in backend/.env",
        ));
    }

    let mut errors: Vec<String> = Vec::new();
    for model in &config.cloud_models {
        match cloud_with_model(client, config, model, text, tone).await {
            Ok(s) => {
                println!("cloud suggestion from model: {model}");
                return Ok(s);
            }
            Err(e) => {
                println!("cloud model {model} failed: {}", e.message);
                errors.push(format!("{model}: {}", e.message));
            }
        }
    }

    Err(ApiError::bad_gateway(format!(
        "all cloud models failed ({})",
        errors.join("; ")
    )))
}

async fn cloud_with_model(
    client: &Client,
    config: &Config,
    model: &str,
    text: &str,
    tone: &str,
) -> Result<Suggestion, ApiError> {
    let attempt = cloud_request(client, config, model, text, tone);
    match tokio::time::timeout(CLOUD_MODEL_TIMEOUT, attempt).await {
        Ok(result) => result,
        Err(_) => Err(ApiError::bad_gateway(format!(
            "no answer in {}s",
            CLOUD_MODEL_TIMEOUT.as_secs()
        ))),
    }
}

async fn cloud_request(
    client: &Client,
    config: &Config,
    model: &str,
    text: &str,
    tone: &str,
) -> Result<Suggestion, ApiError> {
    let url = format!(
        "{}/chat/completions",
        config.cloud_base_url.trim_end_matches('/')
    );
    let body = json!({
        "model": model,
        "temperature": 0.3,
        "messages": [
            { "role": "system", "content": prompts::system_prompt(tone) },
            { "role": "user", "content": prompts::user_prompt(text) }
        ],
        "response_format": { "type": "json_object" }
    });

    let res = client
        .post(&url)
        .bearer_auth(&config.cloud_api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| ApiError::bad_gateway(format!("cloud request failed: {e}")))?;

    let status = res.status();
    let value: Value = res
        .json()
        .await
        .map_err(|e| ApiError::bad_gateway(format!("cloud returned invalid JSON: {e}")))?;

    if !status.is_success() {
        let msg = value["error"]["message"]
            .as_str()
            .unwrap_or("unknown error");
        return Err(ApiError::bad_gateway(format!(
            "cloud error {status}: {msg}"
        )));
    }

    let content = value["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| ApiError::bad_gateway("cloud response has no content"))?;

    parse_suggestion(text, content)
}

async fn local(
    client: &Client,
    config: &Config,
    text: &str,
    tone: &str,
) -> Result<Suggestion, ApiError> {
    let url = format!("{}/api/chat", config.ollama_url.trim_end_matches('/'));
    let body = json!({
        "model": config.ollama_model,
        "stream": false,
        "format": "json",
        "options": { "temperature": 0.3 },
        "messages": [
            { "role": "system", "content": prompts::system_prompt(tone) },
            { "role": "user", "content": prompts::user_prompt(text) }
        ]
    });

    let res = client.post(&url).json(&body).send().await.map_err(|e| {
        ApiError::bad_gateway(format!("local AI request failed: {e}. Is Ollama running?"))
    })?;

    let status = res.status();
    let value: Value = res
        .json()
        .await
        .map_err(|e| ApiError::bad_gateway(format!("local AI returned invalid JSON: {e}")))?;

    if !status.is_success() {
        let msg = value["error"].as_str().unwrap_or("unknown error");
        return Err(ApiError::bad_gateway(format!(
            "local AI error {status}: {msg}. Is the model '{}' pulled?",
            config.ollama_model
        )));
    }

    let content = value["message"]["content"]
        .as_str()
        .ok_or_else(|| ApiError::bad_gateway("local AI response has no content"))?;

    parse_suggestion(text, content)
}

/// Read the JSON object out of the model answer and fill missing fields.
fn parse_suggestion(original: &str, content: &str) -> Result<Suggestion, ApiError> {
    let trimmed = content.trim();
    let start = trimmed.find('{');
    let end = trimmed.rfind('}');

    let json_text = match (start, end) {
        (Some(s), Some(e)) if s < e => &trimmed[s..=e],
        _ => trimmed,
    };

    let raw: RawSuggestion = serde_json::from_str(json_text)
        .map_err(|e| ApiError::bad_gateway(format!("AI answer is not valid JSON: {e}")))?;

    let corrected = raw.corrected.unwrap_or_default().trim().to_string();
    if corrected.is_empty() {
        return Err(ApiError::bad_gateway(
            "AI answer did not include a corrected sentence",
        ));
    }

    let natural = raw.natural.unwrap_or_default().trim().to_string();
    let professional = raw.professional.unwrap_or_default().trim().to_string();
    let alternatives: Vec<String> = raw
        .alternatives
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let detected_tone = raw.detected_tone.unwrap_or_default().trim().to_lowercase();
    let detected_tone = match detected_tone.as_str() {
        "casual" => "casual",
        "professional" => "professional",
        _ => "neutral",
    };

    Ok(Suggestion {
        original: original.to_string(),
        corrected: corrected.clone(),
        natural: if natural.is_empty() {
            corrected.clone()
        } else {
            natural
        },
        professional: if professional.is_empty() {
            corrected
        } else {
            professional
        },
        alternatives,
        explanation: raw.explanation.unwrap_or_default().trim().to_string(),
        detected_tone: detected_tone.to_string(),
    })
}
