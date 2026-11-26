use thiserror::Error;

/// Typed errors across auth storage, Supabase/PostgREST HTTP, seroval, and domain validation.
#[derive(Debug, Error)]
pub enum MerakiError {
    #[error("Not logged in. Run `meraki auth login` or pass valid session credentials.")]
    NotLoggedIn,

    #[error("Your session expired. Please log in again.")]
    AuthExpired(String),

    #[error("Wrong or expired verification code.")]
    WrongMfaCode(String),

    #[error("Too many verification attempts. Please wait a moment and try again.")]
    TooManyAttempts(String),

    #[error("Meraki's server took too long to respond (SQL 57014): {0}")]
    StatementTimeout(String),

    #[error("Transient HTTP error ({status}): {message}")]
    Transient { status: u16, message: String },

    #[error("HTTP {status} from {context}: {body}")]
    Http {
        status: u16,
        context: String,
        body: String,
    },

    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Auth store error: {0}")]
    AuthStore(String),

    #[error("Server function protocol error: {0}")]
    Seroval(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, MerakiError>;

impl MerakiError {
    /// Returns true when the error looks like a dropped connection, timeout, or 408/502/503/504.
    pub fn is_transient(&self) -> bool {
        match self {
            MerakiError::Transient { .. } => true,
            MerakiError::Network(err) => err.is_timeout() || err.is_connect() || err.is_request(),
            _ => false,
        }
    }

    pub fn is_auth_expired(&self) -> bool {
        matches!(self, MerakiError::AuthExpired(_) | MerakiError::NotLoggedIn)
    }

    pub fn http_status(&self) -> Option<u16> {
        match self {
            MerakiError::Transient { status, .. } | MerakiError::Http { status, .. } => {
                Some(*status)
            }
            _ => None,
        }
    }
}
