//! Anthropic Messages API client for vision queries.

use crate::error::NarrateError;
use anyhow::Result;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;

/// The Anthropic API base URL.
const API_BASE: &str = "https://api.anthropic.com/v1";

/// Anthropic API version header value.
const API_VERSION: &str = "2023-06-01";

/// A single content block in a message.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum ContentBlock {
    /// Text content.
    Text {
        /// The text content.
        text: String,
    },
    /// Image content.
    Image {
        /// Image source.
        source: ImageSource,
    },
}

/// Image source for the messages API.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct ImageSource {
    /// Source type (always "base64" for file-based images).
    #[serde(rename = "type")]
    pub(crate) source_type: String,
    /// Media type.
    pub(crate) media_type: String,
    /// Base64-encoded image data.
    pub(crate) data: String,
}

/// A message in the request.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct Message {
    /// Role: "user" or "assistant".
    pub(crate) role: String,
    /// Message content blocks.
    pub(crate) content: Vec<ContentBlock>,
}

/// Anthropic messages API request body.
#[derive(Debug, Serialize)]
pub(crate) struct MessagesRequest {
    /// Model identifier.
    pub(crate) model: String,
    /// Maximum tokens to generate.
    pub(crate) max_tokens: u32,
    /// Optional system prompt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) system: Option<String>,
    /// Message list.
    pub(crate) messages: Vec<Message>,
}

/// Anthropic messages API response.
#[derive(Debug, Deserialize)]
pub(crate) struct MessagesResponse {
    /// Response content blocks.
    pub(crate) content: Vec<ResponseContentBlock>,
    /// Token usage.
    pub(crate) usage: UsageInfo,
    /// Model that generated the response.
    pub(crate) model: String,
}

/// A content block in the response.
#[derive(Debug, Deserialize)]
pub(crate) struct ResponseContentBlock {
    /// Block type.
    #[serde(rename = "type")]
    pub(crate) block_type: String,
    /// Text content (present when type == "text").
    pub(crate) text: Option<String>,
}

/// Token usage information.
#[derive(Debug, Deserialize)]
pub(crate) struct UsageInfo {
    /// Input tokens.
    pub(crate) input_tokens: u64,
    /// Output tokens.
    pub(crate) output_tokens: u64,
}

/// Result of an API call.
#[derive(Debug)]
pub(crate) struct ApiResult {
    /// The text response.
    pub(crate) text: String,
    /// Model that generated it.
    pub(crate) model: String,
    /// Latency in milliseconds.
    pub(crate) latency_ms: u64,
    /// Input tokens used.
    pub(crate) tokens_in: u64,
    /// Output tokens used.
    pub(crate) tokens_out: u64,
}

/// Build a vision request with an image file and prompt.
///
/// # Errors
/// Returns error if the image file cannot be read or encoded.
pub(crate) fn build_vision_request(
    image_path: &Path,
    prompt: &str,
    system_prompt: Option<&str>,
    model: &str,
) -> Result<MessagesRequest, NarrateError> {
    let image_data = std::fs::read(image_path).map_err(|e| {
        NarrateError::CaptureFailed(format!("reading image {}: {e}", image_path.display()))
    })?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&image_data);

    let content = vec![
        ContentBlock::Image {
            source: ImageSource {
                source_type: "base64".to_owned(),
                media_type: "image/png".to_owned(),
                data: encoded,
            },
        },
        ContentBlock::Text {
            text: prompt.to_owned(),
        },
    ];

    Ok(MessagesRequest {
        model: model.to_owned(),
        max_tokens: 1024,
        system: system_prompt.map(str::to_owned),
        messages: vec![Message {
            role: "user".to_owned(),
            content,
        }],
    })
}

/// Send a vision request to the Anthropic API and return the result.
///
/// # Errors
/// Returns error if the API call fails or response cannot be parsed.
pub(crate) fn send_vision_request(
    request: &MessagesRequest,
    api_key: &str,
) -> Result<ApiResult, NarrateError> {
    let client = reqwest::blocking::Client::new();
    let url = format!("{API_BASE}/messages");

    let start = Instant::now();
    let resp = client
        .post(&url)
        .header("x-api-key", api_key)
        .header("anthropic-version", API_VERSION)
        .header("content-type", "application/json")
        .json(request)
        .send()
        .map_err(|e| NarrateError::ApiFailed(format!("request failed: {e}")))?;

    let latency_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);

    let status = resp.status();
    let body = resp
        .text()
        .map_err(|e| NarrateError::ApiFailed(format!("reading response body: {e}")))?;

    if !status.is_success() {
        return Err(NarrateError::ApiFailed(format!(
            "API returned {status}: {body}"
        )));
    }

    let response: MessagesResponse = serde_json::from_str(&body).map_err(|e| {
        NarrateError::ApiFailed(format!("parsing response JSON: {e}\nbody: {body}"))
    })?;

    let text = response
        .content
        .into_iter()
        .filter(|b| b.block_type == "text")
        .filter_map(|b| b.text)
        .collect::<Vec<_>>()
        .join("\n");

    Ok(ApiResult {
        text,
        model: response.model,
        latency_ms,
        tokens_in: response.usage.input_tokens,
        tokens_out: response.usage.output_tokens,
    })
}

/// OCR system prompt for `read_text` subcommand.
pub(crate) const OCR_SYSTEM_PROMPT: &str =
    "You are an OCR assistant. Read and transcribe all visible text in this image exactly as it appears. Return only the transcribed text, no commentary.";

/// System prompt for `find_in_image` — spatial query.
pub(crate) const FIND_SYSTEM_PROMPT: &str =
    "You are a spatial query assistant. When asked if something is present in the image, respond in JSON format: {\"found\": true/false, \"where_natural_language\": \"description of location or 'not found'\"}. Respond ONLY with the JSON object, no other text.";

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    const MODEL_SONNET: &str = "claude-sonnet-4-5";

    fn make_tiny_png(dir: &std::path::Path) -> PathBuf {
        // Minimal valid PNG (1x1 transparent pixel)
        let png_bytes: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, // PNG signature
            0x00, 0x00, 0x00, 0x0d, // IHDR length
            0x49, 0x48, 0x44, 0x52, // "IHDR"
            0x00, 0x00, 0x00, 0x01, // width = 1
            0x00, 0x00, 0x00, 0x01, // height = 1
            0x08, 0x02, // bit depth=8, color type=2 (RGB)
            0x00, 0x00, 0x00, // compression, filter, interlace
            0x90, 0x77, 0x53, 0xde, // CRC
            0x00, 0x00, 0x00, 0x0c, // IDAT length
            0x49, 0x44, 0x41, 0x54, // "IDAT"
            0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, // compressed data
            0x00, 0x02, 0x00, 0x01, // CRC
            0xe2, 0x21, 0xbc, 0x33, // more CRC
            0x00, 0x00, 0x00, 0x00, // IEND length
            0x49, 0x45, 0x4e, 0x44, // "IEND"
            0xae, 0x42, 0x60, 0x82, // CRC
        ];
        let path = dir.join("test.png");
        std::fs::write(&path, png_bytes).expect("write png"); // allowlist: test-code
        path
    }

    #[test]
    fn build_vision_request_encodes_image() {
        let dir = TempDir::new().expect("temp dir"); // allowlist: test-code
        let png = make_tiny_png(dir.path());
        let req = build_vision_request(&png, "what do you see?", None, MODEL_SONNET)
            .expect("build request"); // allowlist: test-code
        assert_eq!(req.model, MODEL_SONNET);
        assert_eq!(req.max_tokens, 1024);
        assert!(req.system.is_none());
        assert_eq!(req.messages.len(), 1);
        let msg = &req.messages[0];
        assert_eq!(msg.role, "user");
        assert_eq!(msg.content.len(), 2);
        // First block should be image
        assert!(matches!(&msg.content[0], ContentBlock::Image { .. }));
        // Second block should be text
        assert!(matches!(&msg.content[1], ContentBlock::Text { text } if text == "what do you see?"));
    }

    #[test]
    fn build_vision_request_with_system_prompt() {
        let dir = TempDir::new().expect("temp dir"); // allowlist: test-code
        let png = make_tiny_png(dir.path());
        let req = build_vision_request(&png, "describe", Some(OCR_SYSTEM_PROMPT), MODEL_SONNET)
            .expect("build request"); // allowlist: test-code
        assert_eq!(req.system.as_deref(), Some(OCR_SYSTEM_PROMPT));
    }

    #[test]
    fn ocr_system_prompt_contains_transcribe() {
        assert!(OCR_SYSTEM_PROMPT.to_lowercase().contains("transcribe"));
    }

    #[test]
    fn find_system_prompt_requires_json_output() {
        assert!(FIND_SYSTEM_PROMPT.contains("JSON"));
        assert!(FIND_SYSTEM_PROMPT.contains("found"));
        assert!(FIND_SYSTEM_PROMPT.contains("where_natural_language"));
    }

    #[test]
    fn find_response_parses_found_true() {
        let json = r#"{"found": true, "where_natural_language": "top-left corner"}"#;
        let parsed: serde_json::Value = serde_json::from_str(json).expect("parse"); // allowlist: test-code
        assert_eq!(parsed["found"], true);
        assert_eq!(parsed["where_natural_language"], "top-left corner");
    }

    #[test]
    fn find_response_parses_found_false() {
        let json = r#"{"found": false, "where_natural_language": "not found"}"#;
        let parsed: serde_json::Value = serde_json::from_str(json).expect("parse");
        assert_eq!(parsed["found"], false);
    }

    #[test]
    fn messages_request_serializes_correctly() {
        let dir = TempDir::new().expect("temp dir");
        let png = make_tiny_png(dir.path());
        let req = build_vision_request(&png, "test", None, MODEL_SONNET).expect("build");
        let json = serde_json::to_value(&req).expect("serialize");
        assert_eq!(json["model"], MODEL_SONNET);
        assert_eq!(json["max_tokens"], 1024);
        let content = &json["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["type"], "base64");
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert!(!content[0]["source"]["data"].as_str().unwrap_or("").is_empty());
    }
}
