//! The request and response bodies of `/api`.

use serde::{Deserialize, Serialize};

use crate::ArtifactSummary;

/// `GET /api/whoami`
#[derive(Debug, Serialize, Deserialize)]
pub struct Whoami {
    /// The Zitadel subject the presented token carries.
    pub sub: String,
    /// The name the server would derive for a push by this identity.
    pub name: String,
}

/// `POST /api/artifacts`
#[derive(Debug, Serialize, Deserialize)]
pub struct PushAccepted {
    pub name: String,
    pub owner: String,
    /// Absolute URL of the artifact's entry file.
    pub url: String,
    /// The visibility the artifact kept: an override does not reset a private
    /// artifact to public, and a retract is undone only by pushing again.
    pub visibility: crate::Visibility,
    pub retracted: bool,
}

/// `GET /api/artifacts`
#[derive(Debug, Serialize, Deserialize)]
pub struct ArtifactList {
    pub artifacts: Vec<ArtifactSummary>,
}

/// `PATCH /api/artifacts/{name}`
#[derive(Debug, Deserialize)]
pub struct PatchVisibility {
    pub visibility: crate::Visibility,
}

/// The error body every API failure answers with.
#[derive(Debug, Serialize)]
pub struct ApiError {
    pub error: String,
}

impl ApiError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            error: message.into(),
        }
    }
}
