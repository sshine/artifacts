//! What an artifact *is*, as the database and the API both see it.

use serde::{Deserialize, Serialize};

/// Who may fetch an artifact's files.
///
/// Private is a middle state, not a weaker retract: a private artifact stays
/// listed for its owner and is served to its owner, while a retracted one is gone
/// for everyone and kept only so it can be told apart from a never-pushed name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Public,
    Private,
}

impl Visibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "public" => Some(Self::Public),
            "private" => Some(Self::Private),
            _ => None,
        }
    }
}

/// One artifact, as `artifact list` reports it and as the index pages link it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactSummary {
    /// The Zitadel subject that owns the artifact.
    pub owner_sub: String,
    /// The owner's name as it appears in URLs.
    pub owner: String,
    pub name: String,
    pub visibility: Visibility,
    pub retracted: bool,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}

impl ArtifactSummary {
    /// The path the artifact's entry file answers at, relative to the host.
    pub fn path(&self) -> String {
        format!("/a/{}/{}", self.owner, self.name)
    }
}
