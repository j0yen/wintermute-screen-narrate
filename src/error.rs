//! Error types for wm-screen-narrate.

use std::fmt;

/// The main error type for this crate.
#[derive(Debug)]
pub(crate) enum NarrateError {
    /// External binary not found on PATH.
    BinaryNotFound {
        /// Name of the missing binary.
        name: String,
    },
    /// Screenshot capture failed.
    CaptureFailed(String),
    /// Anthropic API call failed.
    ApiFailed(String),
    /// JSON parse error.
    JsonError(String),
    /// IO error.
    Io(std::io::Error),
    /// Generic error with message.
    Other(String),
}

impl fmt::Display for NarrateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BinaryNotFound { name } => {
                write!(f, "required binary '{name}' not found on PATH")
            }
            Self::CaptureFailed(msg) => write!(f, "screenshot capture failed: {msg}"),
            Self::ApiFailed(msg) => write!(f, "Anthropic API error: {msg}"),
            Self::JsonError(msg) => write!(f, "JSON error: {msg}"),
            Self::Io(e) => write!(f, "IO error: {e}"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for NarrateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for NarrateError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for NarrateError {
    fn from(e: serde_json::Error) -> Self {
        Self::JsonError(e.to_string())
    }
}
