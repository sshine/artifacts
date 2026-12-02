//! The HTTP half of the CLI: one request per command, with the one retry an
//! expired token earns.

use reqwest::multipart;
use serde_json::Value;
use url::Url;
use wat_common::{ArtifactList, ArtifactSummary, PushAccepted, Visibility, Whoami};

use crate::{config::Credentials, oidc};

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("the server could not be reached: {0}")]
    Http(#[source] reqwest::Error),

    #[error("the server answered in a shape this CLI does not know: {0}")]
    Shape(#[source] serde_json::Error),

    #[error("the server said: {0}")]
    Said(String),

    #[error("the identity provider said: {0}")]
    Provider(#[from] crate::oidc::OidcError),

    #[error("the login is stale and cannot be refreshed; run `wat login`")]
    StaleLogin,
}

/// A file on the way up: its path inside the artifact, and where the bytes are.
pub struct FilePart {
    pub rel: String,
    pub source: std::path::PathBuf,
}

pub struct Wat {
    server: Url,
    http: reqwest::Client,
    credentials: Credentials,
}

impl Wat {
    pub fn new(server: &str, credentials: Credentials) -> Result<Self, ApiError> {
        let server = Url::parse(server)
            .and_then(|base| base.join("api/"))
            .map_err(|source| ApiError::Said(format!("{server:?} is not a server URL: {source}")))?;
        Ok(Self {
            server,
            http: reqwest::Client::new(),
            credentials,
        })
    }

    fn endpoint(&self, path: &str) -> Result<Url, ApiError> {
        self.server
            .join(path)
            .map_err(|source| ApiError::Said(format!("{path:?} is not an API path: {source}")))
    }

    /// Runs one API call, refreshing the stored token once if the server
    /// rejects it as stale.
    ///
    /// The builder is a closure of the token rather than a `RequestBuilder`
    /// held across the retry, because a builder carries the token it was made
    /// with, and the retry is the token changing. It may fail before the
    /// request exists — a part with an unparseable content type — which is
    /// reported as itself rather than as the server's opinion.
    async fn finish<F>(&mut self, build: F) -> Result<Value, ApiError>
    where
        F: Fn(&reqwest::Client, &str) -> Result<reqwest::RequestBuilder, ApiError>,
    {
        let mut response = build(&self.http, &self.credentials.access_token)?
            .send()
            .await
            .map_err(ApiError::Http)?;

        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            self.refresh().await?;
            response = build(&self.http, &self.credentials.access_token)?
                .send()
                .await
                .map_err(ApiError::Http)?;
        }

        let status = response.status();
        let body: Value = response.json().await.map_err(ApiError::Http)?;
        if !status.is_success() {
            return Err(ApiError::Said(
                body.get("error")
                    .and_then(Value::as_str)
                    .unwrap_or(&status.to_string())
                    .to_owned(),
            ));
        }
        Ok(body)
    }

    /// The refresh path a 401 earns, saving what it gets.
    async fn refresh(&mut self) -> Result<(), ApiError> {
        let Some(refresh_token) = self.credentials.refresh_token.clone() else {
            return Err(ApiError::StaleLogin);
        };
        let endpoint = Url::parse(&self.credentials.token_endpoint).map_err(|source| {
            ApiError::Said(format!("the stored token endpoint is not a URL: {source}"))
        })?;
        let tokens = oidc::refresh(
            &self.http,
            &endpoint,
            &self.credentials.client_id,
            &refresh_token,
        )
        .await?;
        self.credentials.access_token = tokens.access_token;
        if tokens.refresh_token.is_some() {
            self.credentials.refresh_token = tokens.refresh_token;
        }
        crate::config::save(&self.credentials)
            .map_err(|source| ApiError::Said(format!("the refreshed login could not be stored: {source}")))?;
        Ok(())
    }

    pub async fn whoami(&mut self) -> Result<Whoami, ApiError> {
        let url = self.endpoint("whoami")?;
        let body = self
            .finish(|http, token| Ok(http.get(url.clone()).bearer_auth(token)))
            .await?;
        serde_json::from_value(body).map_err(ApiError::Shape)
    }

    pub async fn list(&mut self) -> Result<ArtifactList, ApiError> {
        let url = self.endpoint("artifacts")?;
        let body = self
            .finish(|http, token| Ok(http.get(url.clone()).bearer_auth(token)))
            .await?;
        serde_json::from_value(body).map_err(ApiError::Shape)
    }

    pub async fn push(
        &mut self,
        name: &str,
        force: bool,
        files: &[FilePart],
    ) -> Result<PushAccepted, ApiError> {
        // Read up front rather than streamed: the retry below needs a form it
        // can build twice, and a body that streams from a file handle cannot be
        // asked for its bytes again. Artifacts are agent-sized — HTML, CSS,
        // images — not anything a machine has to page in.
        let mut parts = Vec::new();
        for file in files {
            let bytes = std::fs::read(&file.source).map_err(|source| {
                ApiError::Said(format!("{:?} could not be read: {source}", file.source))
            })?;
            // A parsed Mime rather than the string mime_str wants: setting it
            // on a Part is infallible, and the builder below has no way to
            // carry a failure.
            let mime = mime_guess::from_path(&file.source)
                .first()
                .unwrap_or(mime::APPLICATION_OCTET_STREAM);
            parts.push((file.rel.clone(), bytes, mime));
        }

        let name = name.to_owned();
        let force = force.to_string();
        let url = self.endpoint("artifacts")?;
        let body = self
            .finish(move |http, token| {
                let mut form = multipart::Form::new()
                    .text("name", name.clone())
                    .text("force", force.clone());
                for (rel, bytes, mime) in &parts {
                    // The only fallible step in building the form, and one the
                    // parsed Mime above cannot actually trip.
                    let part = multipart::Part::bytes(bytes.clone())
                        .file_name(rel.clone())
                        .mime_str(mime.as_ref())
                        .map_err(ApiError::Http)?;
                    form = form.part("file", part);
                }
                Ok(http.post(url.clone()).bearer_auth(token).multipart(form))
            })
            .await?;
        serde_json::from_value(body).map_err(ApiError::Shape)
    }

    pub async fn set_visibility(
        &mut self,
        name: &str,
        visibility: Visibility,
    ) -> Result<ArtifactSummary, ApiError> {
        let url = self.endpoint(&format!("artifacts/{name}"))?;
        let body = serde_json::json!({ "visibility": visibility });
        let body = self
            .finish(move |http, token| {
                Ok(http.patch(url.clone()).bearer_auth(token).json(&body))
            })
            .await?;
        serde_json::from_value(body).map_err(ApiError::Shape)
    }

    pub async fn retract(&mut self, name: &str) -> Result<ArtifactSummary, ApiError> {
        let url = self.endpoint(&format!("artifacts/{name}"))?;
        let body = self
            .finish(move |http, token| {
                Ok(http.delete(url.clone()).bearer_auth(token))
            })
            .await?;
        serde_json::from_value(body).map_err(ApiError::Shape)
    }
}
