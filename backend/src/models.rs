use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Body for the suggestion endpoints.
#[derive(Debug, Deserialize)]
pub struct SuggestionRequest {
    pub text: String,
    pub tone: Option<String>,
    pub provider: Option<String>,
}

/// One answer for the interface. Same shape for desktop, Android and iOS.
#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub original: String,
    pub corrected: String,
    pub natural: String,
    pub professional: String,
    pub alternatives: Vec<String>,
    pub explanation: String,
    pub detected_tone: String,
}

/// What the AI model returns. Every field is optional so one missing key
/// does not break the whole answer.
#[derive(Debug, Deserialize)]
pub struct RawSuggestion {
    pub corrected: Option<String>,
    pub natural: Option<String>,
    pub professional: Option<String>,
    pub alternatives: Option<Vec<String>>,
    pub explanation: Option<String>,
    pub detected_tone: Option<String>,
}

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    pub fn bad_gateway(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            message: message.into(),
        }
    }

    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}
