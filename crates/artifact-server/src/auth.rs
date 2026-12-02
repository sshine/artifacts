//! OIDC: what the server believes about a token, and why.
//!
//! The provider is Zitadel, but only its standard OIDC surfaces are used —
//! discovery, JWKS and userinfo — so nothing here names Zitadel beyond the
//! endpoints the issuer's own discovery document gives back.

use std::{collections::HashMap, sync::Arc, time::Duration};

use artifact_common::{is_slug, slugify};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::Deserialize;
use tokio::sync::RwLock;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("the issuer's discovery document could not be fetched: {0}")]
    Discovery(#[source] reqwest::Error),

    #[error("the discovery document names issuer {found:?} where {expected:?} was configured")]
    IssuerMismatch { found: String, expected: String },

    #[error("the provider's keys could not be fetched: {0}")]
    Jwks(#[source] reqwest::Error),

    #[error("the {what} the issuer documents is not a URL: {source}")]
    Endpoint {
        what: &'static str,
        source: url::ParseError,
    },

    #[error("the token is not valid: {0}")]
    Invalid(#[source] jsonwebtoken::errors::Error),

    #[error("the token is signed with a key the provider does not publish")]
    UnknownKey,

    #[error("the identity provider did not return a username for this token: {0}")]
    Userinfo(#[source] reqwest::Error),

    #[error("the token's subject has no usable name for URLs")]
    NoName,
}

/// What a validated token says, which is all the API trusts a client to claim.
#[derive(Debug, Clone)]
pub struct Identity {
    pub sub: String,
}

#[derive(Debug, Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
    userinfo_endpoint: String,
}

#[derive(Debug, Deserialize)]
struct Userinfo {
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    loginname: Option<String>,
}

/// The parts of a token the validation reads, after jsonwebtoken has checked the
/// signature, the issuer, the audience and the expiry against the raw payload.
#[derive(Debug, Deserialize)]
struct AccessClaims {
    sub: String,
}

/// An username remembered for a subject, and until when.
struct CachedName {
    name: String,
    good_until: tokio::time::Instant,
}

/// Validates bearer tokens against one issuer, and resolves subjects to names.
#[derive(Clone)]
pub struct Auth {
    issuer: String,
    audience: Arc<String>,
    jwks_uri: Url,
    userinfo_endpoint: Url,
    http: reqwest::Client,
    jwks: Arc<RwLock<JwkSet>>,
    names: Arc<RwLock<HashMap<String, CachedName>>>,
}

/// How long a subject's remembered username stands before userinfo is asked again.
///
/// A push is rare compared to a fetch, so the latency of the one userinfo call
/// an expiry costs lands on the operation that least notices it.
const NAME_TTL: Duration = Duration::from_secs(300);

impl Auth {
    /// Reads the issuer's discovery document and primes its key set.
    pub async fn discover(
        issuer: &str,
        audience: &str,
        http: reqwest::Client,
    ) -> Result<Self, AuthError> {
        let discovery_url = Url::parse(issuer)
            .and_then(|base| base.join(".well-known/openid-configuration"))
            .map_err(|source| AuthError::Endpoint {
                what: "discovery endpoint",
                source,
            })?;

        let discovery: Discovery = http
            .get(discovery_url)
            .send()
            .await
            .and_then(|response| response.error_for_status())
            .map_err(AuthError::Discovery)?
            .json()
            .await
            .map_err(AuthError::Discovery)?;

        if discovery.issuer != issuer {
            return Err(AuthError::IssuerMismatch {
                found: discovery.issuer,
                expected: issuer.to_owned(),
            });
        }

        let auth = Self {
            issuer: issuer.to_owned(),
            audience: Arc::new(audience.to_owned()),
            jwks_uri: Url::parse(&discovery.jwks_uri).map_err(|source| AuthError::Endpoint {
                what: "JWKS endpoint",
                source,
            })?,
            userinfo_endpoint: Url::parse(&discovery.userinfo_endpoint).map_err(|source| {
                AuthError::Endpoint {
                    what: "userinfo endpoint",
                    source,
                }
            })?,
            http,
            jwks: Arc::new(RwLock::new(JwkSet { keys: Vec::new() })),
            names: Arc::new(RwLock::new(HashMap::new())),
        };
        auth.refresh_keys().await?;
        Ok(auth)
    }

    async fn refresh_keys(&self) -> Result<(), AuthError> {
        let jwks: JwkSet = self
            .http
            .get(self.jwks_uri.clone())
            .send()
            .await
            .and_then(|response| response.error_for_status())
            .map_err(AuthError::Jwks)?
            .json()
            .await
            .map_err(AuthError::Jwks)?;
        *self.jwks.write().await = jwks;
        Ok(())
    }

    /// Checks a bearer token and returns the subject it names.
    ///
    /// A key the cached set does not know triggers one refresh before giving up,
    /// which is what a provider rotating its signing keys looks like from here.
    pub async fn validate(&self, token: &str) -> Result<Identity, AuthError> {
        match self.validate_with_cached_keys(token).await {
            Ok(identity) => Ok(identity),
            Err(AuthError::UnknownKey) => {
                self.refresh_keys().await?;
                self.validate_with_cached_keys(token).await
            }
            Err(err) => Err(err),
        }
    }

    async fn validate_with_cached_keys(&self, token: &str) -> Result<Identity, AuthError> {
        let header = decode_header(token).map_err(AuthError::Invalid)?;
        let Some(kid) = header.kid else {
            return Err(AuthError::UnknownKey);
        };

        // The key set is read under the lock and validated outside it: decoding
        // is CPU work, and a slow token should not hold the refresh path.
        let key = {
            let jwks = self.jwks.read().await;
            jwks.keys
                .iter()
                .find(|jwk| jwk.common.key_id.as_deref() == Some(kid.as_str()))
                .cloned()
        }
        .map(|jwk| DecodingKey::from_jwk(&jwk))
        .transpose()
        .map_err(AuthError::Invalid)?;

        let Some(key) = key else {
            return Err(AuthError::UnknownKey);
        };

        let mut validation = Validation::new(Algorithm::RS256);
        // The RSA family only: jsonwebtoken 11 refuses a Validation whose
        // algorithms span families, because one key cannot honour both, so a
        // provider that rotated to EC keys would be a code change here rather
        // than a list entry.
        validation.algorithms = vec![Algorithm::RS256, Algorithm::RS384, Algorithm::RS512];
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[self.audience.as_str()]);

        let data = decode::<AccessClaims>(token, &key, &validation).map_err(AuthError::Invalid)?;
        Ok(Identity {
            sub: data.claims.sub,
        })
    }

    /// The owner name a push under this token would be filed under.
    ///
    /// Asked of userinfo rather than taken from the client, because the name is
    /// the URL, and a client that got to choose it could file itself under
    /// someone else's. Cached per subject: the token is the same one the
    /// middleware already validated.
    pub async fn owner_name(&self, token: &str, sub: &str) -> Result<String, AuthError> {
        let now = tokio::time::Instant::now();
        if let Some(hit) = self.names.read().await.get(sub) {
            if hit.good_until > now {
                return Ok(hit.name.clone());
            }
        }

        let userinfo: Userinfo = self
            .http
            .get(self.userinfo_endpoint.clone())
            .bearer_auth(token)
            .send()
            .await
            .and_then(|response| response.error_for_status())
            .map_err(AuthError::Userinfo)?
            .json()
            .await
            .map_err(AuthError::Userinfo)?;

        // loginname is Zitadel's, preferred_username is the standard claim; one
        // of them is always there, and slugify takes the local part of either.
        let label = userinfo
            .preferred_username
            .or(userinfo.loginname)
            .as_deref()
            .and_then(slugify)
            .filter(|name| is_slug(name))
            .ok_or(AuthError::NoName)?;

        self.names.write().await.insert(
            sub.to_owned(),
            CachedName {
                name: label.clone(),
                good_until: now + NAME_TTL,
            },
        );
        Ok(label)
    }
}
