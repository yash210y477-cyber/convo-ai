mod ai;
mod config;
mod models;
mod prompts;

use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::State,
    http::{header, HeaderValue, Method},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tower_http::cors::{AllowOrigin, CorsLayer};

use config::Config;
use models::{ApiError, Suggestion, SuggestionRequest};

const MAX_TEXT_CHARS: usize = 4000;

#[derive(Clone)]
struct AppState {
    config: Arc<Config>,
    client: reqwest::Client,
    // Ollama runs on this computer, so it must not go through a system proxy.
    // Local models can be slow on low-end devices, so the timeout is longer.
    local_client: reqwest::Client,
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let config = Config::from_env();
    let addr = format!("{}:{}", config.host, config.port);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .expect("failed to build HTTP client");
    let local_client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(180))
        .build()
        .expect("failed to build local HTTP client");

    let state = AppState {
        config: Arc::new(config),
        client,
        local_client,
    };

    // Only the Convo AI desktop page may call this server.
    // Tauri (WebView2) sends tauri.localhost as the origin. "null" is the origin
    // that Electron sends when it loads the built page from a file.
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list([
            HeaderValue::from_static("http://127.0.0.1:5173"),
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://tauri.localhost"),
            HeaderValue::from_static("https://tauri.localhost"),
            HeaderValue::from_static("tauri://localhost"),
            HeaderValue::from_static("null"),
        ]))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/settings", get(settings))
        .route("/api/v1/suggest", post(suggest))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("cannot bind {addr}: {e}"));

    println!("Convo AI backend is running on http://{addr}");
    axum::serve(listener, app).await.expect("server error");
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn settings(State(state): State<AppState>) -> Json<Value> {
    let c = &state.config;
    Json(json!({
        "default_provider": "auto",
        "cloud_configured": c.cloud_ready(),
        "cloud_base_url": c.cloud_base_url,
        "cloud_model": c.cloud_model,
        "cloud_models": c.cloud_models,
        "ollama_url": c.ollama_url,
        "ollama_model": c.ollama_model
    }))
}

async fn suggest(
    State(state): State<AppState>,
    Json(req): Json<SuggestionRequest>,
) -> Result<Json<Suggestion>, ApiError> {
    let text = req.text.trim();
    if text.is_empty() {
        return Err(ApiError::bad_request("text is empty"));
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(ApiError::bad_request(format!(
            "text is too long. The limit is {MAX_TEXT_CHARS} characters."
        )));
    }

    let tone = prompts::normalize_tone(req.tone.as_deref());
    let provider = req.provider.as_deref().unwrap_or("auto");

    let suggestion = ai::generate(
        &state.client,
        &state.local_client,
        &state.config,
        text,
        tone,
        provider,
    )
    .await?;
    Ok(Json(suggestion))
}
