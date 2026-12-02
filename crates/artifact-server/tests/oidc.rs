//! The throwaway identity provider the tests log in against.
//!
//! Everything the server asks an issuer for — discovery, JWKS, userinfo — is
//! served from a loopback listener by fixtures that live in this directory, so
//! no test reaches the real provider, and the tokens are forged with the one
//! key pair that exists only here.

#![allow(clippy::expect_used)]

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use axum::{Json, Router, routing::get};
use jsonwebtoken::{EncodingKey, Header};

pub const KEY_PEM: &str = include_str!("fixtures/key.pem");
pub const JWKS: &str = include_str!("fixtures/jwks.json");
pub const AUDIENCE: &str = "artifact-cli";
pub const KID: &str = "artifact-test-key";

/// What a forged token says about itself.
#[derive(Clone)]
pub struct Subject {
    pub sub: String,
    pub name: String,
}

/// A stub issuer: the endpoints the server uses, nothing else.
pub struct StubOidc {
    issuer: String,
    /// Start empty, publish on the second fetch: the refresh path is only
    /// exercised when the first key set a client saw was the wrong one.
    hold_back_keys: AtomicBool,
    subjects: Vec<Subject>,
}

impl StubOidc {
    /// Serves on a loopback port and returns itself, ready to forge tokens as
    /// the issuer it turned out to be.
    pub async fn spawn(subjects: Vec<Subject>) -> Arc<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("loopback bind");
        let issuer = format!("http://{}", listener.local_addr().expect("addr"));
        let stub = Arc::new(Self {
            issuer,
            hold_back_keys: AtomicBool::new(false),
            subjects,
        });

        let router = stub.clone().router();
        tokio::spawn(async move {
            // The listener lives as long as the test process; a suite is short.
            axum::serve(listener, router)
                .await
                .expect("stub issuer serves");
        });
        stub
    }

    /// Serves an empty key set until the next refresh.
    ///
    /// `allow` rather than `expect`: this module compiles into every test
    /// binary, and the one that exercises key rotation is not the one that
    /// exercises the router.
    #[allow(dead_code)]
    pub fn hold_back_keys(&self) {
        self.hold_back_keys.store(true, Ordering::SeqCst);
    }

    /// The issuer URL this stub answers as.
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/keys", get(keys))
            .route("/userinfo", get(userinfo))
            .with_state(self.clone())
    }

    /// Forges the token this subject would have been granted.
    pub fn token(&self, subject: &Subject) -> String {
        self.token_with(
            subject,
            AUDIENCE,
            chrono::Utc::now() + chrono::Duration::hours(1),
        )
    }

    pub fn token_with(
        &self,
        subject: &Subject,
        audience: &str,
        expires: chrono::DateTime<chrono::Utc>,
    ) -> String {
        let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = Some(KID.to_owned());

        let claims = serde_json::json!({
            "iss": self.issuer,
            "sub": subject.sub,
            "aud": audience,
            "exp": expires.timestamp(),
            "iat": chrono::Utc::now().timestamp(),
        });

        jsonwebtoken::encode(
            &header,
            &claims,
            &EncodingKey::from_rsa_pem(KEY_PEM.as_bytes()).expect("fixture key parses"),
        )
        .expect("token encodes")
    }
}

async fn discovery(
    axum::extract::State(stub): axum::extract::State<Arc<StubOidc>>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "issuer": stub.issuer,
        "jwks_uri": format!("{}/keys", stub.issuer),
        "userinfo_endpoint": format!("{}/userinfo", stub.issuer),
        "device_authorization_endpoint": format!("{}/device", stub.issuer),
    }))
}

async fn keys(
    axum::extract::State(stub): axum::extract::State<Arc<StubOidc>>,
) -> (axum::http::StatusCode, String) {
    if stub.hold_back_keys.load(Ordering::SeqCst) {
        // One fetch with nothing in it, then the real set: what a provider
        // rotating keys between two requests looks like from the client side.
        stub.hold_back_keys.store(false, Ordering::SeqCst);
        return (axum::http::StatusCode::OK, r#"{"keys":[]}"#.to_owned());
    }
    (axum::http::StatusCode::OK, JWKS.to_owned())
}

async fn userinfo(
    axum::extract::State(stub): axum::extract::State<Arc<StubOidc>>,
    headers: axum::http::header::HeaderMap,
) -> (axum::http::StatusCode, Json<serde_json::Value>) {
    // Reading the subject back out of the token it presented keeps the stub
    // honest: userinfo answers for whoever asks, as the real endpoint does.
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();

    // base64url without padding, decoded by hand rather than pulling a base64
    // crate into a fixture: six bits at a time into the byte buffer.
    let payload = token.split('.').nth(1).unwrap_or_default();
    let alphabet: std::collections::HashMap<u8, u32> =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
            .iter()
            .enumerate()
            .map(|(i, c)| (*c, i as u32))
            .collect();
    let mut buffer = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for byte in payload.bytes() {
        if let Some(value) = alphabet.get(&byte) {
            acc = (acc << 6) | value;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                buffer.push((acc >> bits) as u8);
            }
        }
    }

    let claims: serde_json::Value = serde_json::from_slice(&buffer).unwrap_or_default();
    let sub = claims
        .get("sub")
        .and_then(|v| v.as_str())
        .unwrap_or_default();

    match stub.subjects.iter().find(|subject| subject.sub == sub) {
        Some(subject) => (
            axum::http::StatusCode::OK,
            Json(serde_json::json!({
                "sub": subject.sub,
                "preferred_username": format!("{}@shine.town", subject.name),
            })),
        ),
        None => (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error": "unknown subject"})),
        ),
    }
}
