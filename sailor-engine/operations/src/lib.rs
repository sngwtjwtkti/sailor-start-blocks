//! Native operational services. Privileged calls belong in an authenticated host,
//! never inside an untrusted game process. Platform support is evidence-based.
pub mod input;
pub mod locale;
pub mod compatibility;
pub mod studio;
pub mod release;
pub mod passkeys;
pub mod webhooks;
pub mod benchmark;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("access denied")]
    Denied,
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("expired or revoked")]
    Expired,
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("platform verification unavailable: {0}")]
    Unavailable(String),
}
pub type Result<T> = std::result::Result<T, Error>;