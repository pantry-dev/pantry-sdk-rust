use serde::Deserialize;
use std::fmt;

/// Errors thrown by the Pantry client.
#[derive(Debug, Clone)]
pub struct PantryError {
    pub message: String,
    pub status: u16,
    pub code: Option<String>,
    pub request_id: Option<String>,
}

impl PantryError {
    pub fn new(message: impl Into<String>, status: u16) -> Self {
        Self {
            message: message.into(),
            status,
            code: None,
            request_id: None,
        }
    }
}

impl fmt::Display for PantryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.code {
            Some(code) => write!(f, "pantry: {} (status {}, code {})", self.message, self.status, code),
            None => write!(f, "pantry: {} (status {})", self.message, self.status),
        }
    }
}

impl std::error::Error for PantryError {}

#[derive(Debug, Deserialize)]
pub(crate) struct ErrorBody {
    pub code: Option<String>,
    pub message: Option<String>,
}
