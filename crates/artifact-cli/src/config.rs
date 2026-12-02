//! The stored login: what `artifact login` writes and every other command reads.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("no config directory: HOME is not set and XDG has nothing")]
    NoConfigDir,

    #[error("the stored login could not be read: {source}")]
    Read { source: std::io::Error },

    #[error("the stored login is not valid: {source}")]
    Parse { source: serde_json::Error },

    #[error("the login could not be stored: {source}")]
    Write { source: std::io::Error },
}

/// What `artifact login` leaves behind.
///
/// The endpoints are written down rather than re-discovered on every call, so a
/// refresh after an expired token is one request instead of two, and so a token
/// keeps working against a provider whose discovery document moves.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub issuer: String,
    pub client_id: String,
    pub token_endpoint: String,
    pub userinfo_endpoint: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// The subject, as the login flow saw it. Reported by `whoami` against the
    /// server, and kept here so a stale token is diagnosable offline.
    pub sub: String,
    /// The owner name the server derives for this identity.
    pub name: String,
}

/// Where the login lives, or `None` on a machine with no config directory.
pub fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("artifact").join("credentials.json"))
}

pub fn load() -> Result<Option<Credentials>, ConfigError> {
    let Some(path) = path() else {
        return Ok(None);
    };
    match std::fs::read_to_string(&path) {
        Ok(raw) => Ok(Some(
            serde_json::from_str(&raw).map_err(|source| ConfigError::Parse { source })?,
        )),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ConfigError::Read { source }),
    }
}

pub fn save(credentials: &Credentials) -> Result<(), ConfigError> {
    let Some(path) = path() else {
        return Err(ConfigError::NoConfigDir);
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| ConfigError::Write { source })?;
    }
    let raw = serde_json::to_string_pretty(credentials)
        .map_err(|source| ConfigError::Parse { source })?;
    std::fs::write(&path, raw).map_err(|source| ConfigError::Write { source })
}
