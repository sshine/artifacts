//! The OIDC device flow: how `wat login` gets a token without a browser to
//! redirect into, and how an expired one is replaced.

use serde::Deserialize;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum OidcError {
    #[error("the provider could not be reached: {0}")]
    Http(#[source] reqwest::Error),

    #[error("the provider answered in a shape this CLI does not know: {0}")]
    Shape(#[source] serde_json::Error),

    #[error("the device login was denied")]
    Denied,

    #[error("the device login window expired; start again")]
    Expired,

    #[error("the provider rejected the refresh: log in again")]
    RefreshRejected,

    #[error("{what} is not a URL the provider documents: {source}")]
    Endpoint {
        what: &'static str,
        source: url::ParseError,
    },
}

/// The endpoints one issuer's discovery document gives back.
#[derive(Debug, Clone)]
pub struct Discovery {
    pub device_authorization_endpoint: Url,
    pub token_endpoint: Url,
    pub userinfo_endpoint: Url,
}

#[derive(Debug, Deserialize)]
struct DiscoveryDoc {
    device_authorization_endpoint: String,
    token_endpoint: String,
    userinfo_endpoint: String,
}

/// What the device authorization endpoint hands out for a login attempt.
#[derive(Debug, Deserialize)]
pub struct DeviceChallenge {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    /// Seconds.
    pub expires_in: u64,
    /// Seconds between polls.
    #[serde(default)]
    pub interval: Option<u64>,
}

/// What a granted login — or a refresh — answers with.
#[derive(Debug, Deserialize)]
pub struct TokenSet {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Userinfo {
    /// The OIDC-mandated subject: who the token is.
    pub sub: String,
    #[serde(default)]
    pub preferred_username: Option<String>,
    #[serde(default)]
    pub loginname: Option<String>,
}

impl Userinfo {
    /// The label the server would slugify into an owner name.
    pub fn label(&self) -> Option<&str> {
        self.preferred_username
            .as_deref()
            .or(self.loginname.as_deref())
    }
}

pub async fn discover(issuer: &str, http: &reqwest::Client) -> Result<Discovery, OidcError> {
    let url = Url::parse(issuer)
        .and_then(|base| base.join(".well-known/openid-configuration"))
        .map_err(|source| OidcError::Endpoint {
            what: "the issuer",
            source,
        })?;

    let doc: DiscoveryDoc = http
        .get(url)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(OidcError::Http)?
        .json()
        .await
        .map_err(OidcError::Http)?;

    let parse = |what: &'static str, raw: &str| {
        Url::parse(raw).map_err(|source| OidcError::Endpoint { what, source })
    };
    Ok(Discovery {
        device_authorization_endpoint: parse("the device authorization endpoint", &doc.device_authorization_endpoint)?,
        token_endpoint: parse("the token endpoint", &doc.token_endpoint)?,
        userinfo_endpoint: parse("the userinfo endpoint", &doc.userinfo_endpoint)?,
    })
}

/// Asks the provider for a device login the human completes in a browser
/// somewhere else.
pub async fn request_device(
    http: &reqwest::Client,
    endpoint: &Url,
    client_id: &str,
) -> Result<DeviceChallenge, OidcError> {
    // offline_access is what asks for a refresh token: an access token lives
    // hours, and `wat login` is meant to be rare.
    http.post(endpoint.clone())
        .form(&[
            ("client_id", client_id),
            ("scope", "openid profile email offline_access"),
        ])
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(OidcError::Http)?
        .json()
        .await
        .map_err(OidcError::Http)
}

/// What a poll of the token endpoint ended in.
pub enum DevicePoll {
    Granted(TokenSet),
    /// Not yet; poll again after the returned seconds.
    Pending(u64),
}

/// One poll of the token endpoint. Polling one request at a time — rather than a
/// loop in here — is what lets the caller print and decide between polls.
pub async fn poll_token(
    http: &reqwest::Client,
    token_endpoint: &Url,
    client_id: &str,
    device_code: &str,
) -> Result<DevicePoll, OidcError> {
    let response = http
        .post(token_endpoint.clone())
        .form(&[
            (
                "grant_type",
                "urn:ietf:params:oauth:grant-type:device_code",
            ),
            ("client_id", client_id),
            ("device_code", device_code),
        ])
        .send()
        .await
        .map_err(OidcError::Http)?;

    let status = response.status();
    let body: serde_json::Value = response.json().await.map_err(OidcError::Http)?;

    if status.is_success() {
        return Ok(DevicePoll::Granted(
            serde_json::from_value(body).map_err(OidcError::Shape)?,
        ));
    }

    match body
        .get("error")
        .and_then(|error| error.as_str())
        .unwrap_or_default()
    {
        "authorization_pending" => Ok(DevicePoll::Pending(5)),
        "slow_down" => Ok(DevicePoll::Pending(10)),
        "access_denied" => Err(OidcError::Denied),
        "expired_token" => Err(OidcError::Expired),
        _ => Err(OidcError::RefreshRejected),
    }
}

/// Trades a refresh token for a fresh access token.
pub async fn refresh(
    http: &reqwest::Client,
    token_endpoint: &Url,
    client_id: &str,
    refresh_token: &str,
) -> Result<TokenSet, OidcError> {
    http.post(token_endpoint.clone())
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|source| match source.status() {
            Some(reqwest::StatusCode::BAD_REQUEST) => OidcError::RefreshRejected,
            _ => OidcError::Http(source),
        })?
        .json()
        .await
        .map_err(OidcError::Http)
}

/// Asks the provider who a token belongs to, as the last step of a login.
pub async fn userinfo(
    http: &reqwest::Client,
    userinfo_endpoint: &Url,
    access_token: &str,
) -> Result<Userinfo, OidcError> {
    http.get(userinfo_endpoint.clone())
        .bearer_auth(access_token)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(OidcError::Http)?
        .json()
        .await
        .map_err(OidcError::Http)
}
