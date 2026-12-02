//! The auth layer against a stub issuer: what a token is worth, and what the
//! key-rotation refresh path costs.

#![allow(clippy::expect_used)]

mod oidc;

use std::sync::Arc;

use artifact_server::auth::Auth;

use oidc::{AUDIENCE, StubOidc, Subject};

async fn auth(stub: &Arc<StubOidc>) -> Auth {
    Auth::discover(stub.issuer(), AUDIENCE, reqwest::Client::new())
        .await
        .expect("the stub issuer is discoverable")
}

fn simon() -> Subject {
    Subject {
        sub: "sub-simon".to_owned(),
        name: "simon".to_owned(),
    }
}

#[tokio::test]
async fn a_wellformed_token_yields_its_subject() {
    let stub = StubOidc::spawn(vec![simon()]).await;
    let auth = auth(&stub).await;

    let identity = auth
        .validate(&stub.token(&simon()))
        .await
        .expect("a signed token validates");
    assert_eq!(identity.sub, "sub-simon");

    let name = auth
        .owner_name(&stub.token(&simon()), &identity.sub)
        .await
        .expect("userinfo answers for the subject");
    // The local part of the userinfo name, which is what a URL is built from.
    assert_eq!(name, "simon");
}

#[tokio::test]
async fn a_token_for_another_audience_is_refused() {
    let stub = StubOidc::spawn(vec![simon()]).await;
    let auth = auth(&stub).await;

    let token = stub.token_with(&simon(), "some-other-client", hours(1));
    assert!(auth.validate(&token).await.is_err());
}

#[tokio::test]
async fn an_expired_token_is_refused() {
    let stub = StubOidc::spawn(vec![simon()]).await;
    let auth = auth(&stub).await;

    let token = stub.token_with(&simon(), AUDIENCE, hours(-1));
    assert!(auth.validate(&token).await.is_err());
}

#[tokio::test]
async fn a_key_the_cache_does_not_know_is_fetched_once_more() {
    let stub = StubOidc::spawn(vec![simon()]).await;
    // The discovery fetch that follows will see an empty key set; the first
    // validation must find nothing, refresh, and succeed anyway — which is
    // what a provider rotating its keys between two requests looks like.
    stub.hold_back_keys();

    let auth = auth(&stub).await;
    let identity = auth
        .validate(&stub.token(&simon()))
        .await
        .expect("a rotated key is found on the second fetch");
    assert_eq!(identity.sub, "sub-simon");
}

fn hours(offset: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now() + chrono::Duration::hours(offset)
}
