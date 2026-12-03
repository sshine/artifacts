//! The public listener end to end: a push, a fetch, the states an artifact can
//! be talked into, and the things a client must not be able to do to a path.

#![allow(clippy::expect_used)]

mod oidc;

use artifact_server::{
    auth::Auth,
    db::Db,
    http::{AppState, router},
    store::Store,
};
use reqwest::multipart;

use oidc::{AUDIENCE, StubOidc, Subject};

struct Server {
    url: String,
    token: String,
    other_token: String,
}

/// A server answering on a loopback port, logged in as two identities: the one
/// whose token `server.token` carries, and a stranger to test the states
/// against.
async fn server() -> Server {
    let stub = StubOidc::spawn(vec![simon(), other()]).await;
    let auth = Auth::discover(stub.issuer(), AUDIENCE, reqwest::Client::new())
        .await
        .expect("stub issuer");

    let data_dir = tempfile::tempdir().expect("data dir");
    let db = Db::open(data_dir.path()).await.expect("database");
    let state = AppState::new(
        db,
        Store::new(data_dir.path().to_owned()),
        auth,
        "http://artifact.test".to_owned(),
        1024 * 1024,
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    // The directory the files and database live in has to outlive the
    // listener; forget it rather than race the suite's shutdown.
    std::mem::forget(data_dir);
    tokio::spawn(async move {
        axum::serve(listener, router(state))
            .await
            .expect("the test server serves");
    });

    Server {
        token: stub.token(&simon()),
        other_token: stub.token(&other()),
        url,
    }
}

fn simon() -> Subject {
    Subject {
        sub: "sub-simon".to_owned(),
        name: "simon".to_owned(),
    }
}

fn other() -> Subject {
    Subject {
        sub: "sub-other".to_owned(),
        name: "other".to_owned(),
    }
}

fn form(name: &str, force: bool, files: &[(&str, &str)]) -> multipart::Form {
    let mut form = multipart::Form::new()
        .text("name", name.to_owned())
        .text("force", force.to_string());
    for (rel, body) in files {
        // String::from rather than to_owned: the parts borrow nothing, and the
        // doubly-indirected tuple here is exactly where a borrowed Cow would
        // otherwise sneak in.
        let part = multipart::Part::text(String::from(*body)).file_name(String::from(*rel));
        form = form.part("file", part);
    }
    form
}

async fn push(
    server: &Server,
    name: &str,
    force: bool,
    files: &[(&str, &str)],
) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{}/api/artifacts", server.url))
        .bearer_auth(&server.token)
        .multipart(form(name, force, files))
        .send()
        .await
        .expect("the push reaches the server")
}

#[tokio::test]
async fn a_push_answers_with_a_url_that_serves_its_entry_file() {
    let server = server().await;
    let response = push(
        &server,
        "blop-pen",
        false,
        &[
            ("index.html", "<html><body>blop</body></html>"),
            ("assets/app.js", "console.log('blop');"),
        ],
    )
    .await;

    assert_eq!(response.status(), reqwest::StatusCode::CREATED);
    let accepted: serde_json::Value = response.json().await.expect("a push answers in JSON");
    let url = accepted["url"].as_str().expect("a url").to_owned();
    assert_eq!(url, "http://artifact.test/a/simon/blop-pen/");

    // The slashless spelling redirects, and the file is served under the
    // trailing slash its relative references need.
    let client = reqwest::Client::new();
    let page = client
        .get(format!("{}/a/simon/blop-pen/", server.url))
        .send()
        .await
        .expect("fetch");
    assert_eq!(page.status(), reqwest::StatusCode::OK);
    let body = page.text().await.expect("body");
    assert!(body.contains("blop"), "{body}");

    let asset = client
        .get(format!("{}/a/simon/blop-pen/assets/app.js", server.url))
        .send()
        .await
        .expect("fetch");
    assert_eq!(asset.status(), reqwest::StatusCode::OK);
    assert_eq!(
        asset.headers()[reqwest::header::CONTENT_TYPE],
        "text/javascript"
    );
}

#[tokio::test]
async fn the_same_name_twice_needs_force() {
    let server = server().await;
    let files = [("index.html", "<html></html>")];
    push(&server, "art", false, &files).await;

    let refused = push(&server, "art", false, &files).await;
    assert_eq!(refused.status(), reqwest::StatusCode::CONFLICT);

    let forced = push(&server, "art", true, &files).await;
    assert_eq!(forced.status(), reqwest::StatusCode::CREATED);
}

#[tokio::test]
async fn a_private_artifact_is_invisible_except_to_its_owner() {
    let server = server().await;
    push(
        &server,
        "art",
        false,
        &[("index.html", "<html><body>private</body></html>")],
    )
    .await;

    let client = reqwest::Client::new();
    let patch = client
        .patch(format!("{}/api/artifacts/art", server.url))
        .bearer_auth(&server.token)
        .json(&serde_json::json!({ "visibility": "private" }))
        .send()
        .await
        .expect("patch");
    assert_eq!(patch.status(), reqwest::StatusCode::OK);

    // Anonymous: 404, and indistinguishable from a name that never was.
    let anonymous = client
        .get(format!("{}/a/simon/art/", server.url))
        .send()
        .await
        .expect("fetch");
    assert_eq!(anonymous.status(), reqwest::StatusCode::NOT_FOUND);

    // Another identity: also 404.
    let stranger = client
        .get(format!("{}/a/simon/art/", server.url))
        .bearer_auth(&server.other_token)
        .send()
        .await
        .expect("fetch");
    assert_eq!(stranger.status(), reqwest::StatusCode::NOT_FOUND);

    // The owner: served.
    let owner = client
        .get(format!("{}/a/simon/art/", server.url))
        .bearer_auth(&server.token)
        .send()
        .await
        .expect("fetch");
    assert_eq!(owner.status(), reqwest::StatusCode::OK);
    assert!(owner.text().await.expect("body").contains("private"));
}

#[tokio::test]
async fn the_owner_page_lists_only_public_unretracted_artifacts() {
    let server = server().await;
    let client = reqwest::Client::new();

    for name in ["shown", "hidden", "gone"] {
        push(&server, name, false, &[("index.html", "<html></html>")]).await;
    }

    let patch = client
        .patch(format!("{}/api/artifacts/hidden", server.url))
        .bearer_auth(&server.token)
        .json(&serde_json::json!({ "visibility": "private" }))
        .send()
        .await
        .expect("patch");
    assert_eq!(patch.status(), reqwest::StatusCode::OK);

    let retract = client
        .delete(format!("{}/api/artifacts/gone", server.url))
        .bearer_auth(&server.token)
        .send()
        .await
        .expect("retract");
    assert_eq!(retract.status(), reqwest::StatusCode::OK);

    // Both the slashless spelling and the one people paste.
    for path in ["/a/simon", "/a/simon/"] {
        let page = client
            .get(format!("{}{path}", server.url))
            .send()
            .await
            .expect("the owner page answers");
        assert_eq!(page.status(), reqwest::StatusCode::OK, "{path}");
        let body = page.text().await.expect("body");
        assert!(body.contains("simon / shown"), "{path}: {body}");
        // A private artifact stays listed for its owner, not for the public page.
        assert!(!body.contains("hidden"), "{path}: {body}");
        assert!(!body.contains("gone"), "{path}: {body}");
    }
}

#[tokio::test]
async fn a_retracted_artifact_is_gone_but_listed_as_retracted() {
    let server = server().await;
    push(
        &server,
        "art",
        false,
        &[("index.html", "<html><body>gone</body></html>")],
    )
    .await;

    let client = reqwest::Client::new();
    let retract = client
        .delete(format!("{}/api/artifacts/art", server.url))
        .bearer_auth(&server.token)
        .send()
        .await
        .expect("retract");
    assert_eq!(retract.status(), reqwest::StatusCode::OK);

    let page = client
        .get(format!("{}/a/simon/art/", server.url))
        .send()
        .await
        .expect("fetch");
    assert_eq!(page.status(), reqwest::StatusCode::NOT_FOUND);

    let list: serde_json::Value = client
        .get(format!("{}/api/artifacts", server.url))
        .bearer_auth(&server.token)
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("a list answers in JSON");
    assert_eq!(list["artifacts"][0]["retracted"], true);

    // And pushing under the name again revives it, per the contract.
    let revived = push(
        &server,
        "art",
        false,
        &[("index.html", "<html><body>back</body></html>")],
    )
    .await;
    assert_eq!(revived.status(), reqwest::StatusCode::CREATED);
}

#[tokio::test]
async fn a_traversal_path_is_not_served() {
    let server = server().await;
    push(&server, "art", false, &[("index.html", "<html></html>")]).await;

    // Percent-encoded, or the HTTP client resolves the dots away client-side
    // and the server never sees the spelling its sanitiser exists to judge.
    let response = reqwest::Client::new()
        .get(format!("{}/a/simon/art/%2e%2e/staging", server.url))
        .send()
        .await
        .expect("fetch");
    assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_push_without_a_token_is_refused() {
    let server = server().await;
    let response = reqwest::Client::new()
        .post(format!("{}/api/artifacts", server.url))
        .multipart(form("art", false, &[("index.html", "<html></html>")]))
        .send()
        .await
        .expect("the push reaches the server");
    assert_eq!(response.status(), reqwest::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_front_page_is_the_animation_and_not_one_word_more() {
    let server = server().await;
    let client = reqwest::Client::new();

    let page = client
        .get(format!("{}/", server.url))
        .send()
        .await
        .expect("the front page answers");
    assert_eq!(page.status(), reqwest::StatusCode::OK);
    let body = page.text().await.expect("html");
    assert!(body.contains(r#"id="stage""#), "{body}");
    // No pitch, no instructions: a page that explains itself was not asked for.
    assert!(!body.contains("artifact bin"), "{body}");
    assert!(!body.contains("Push"), "{body}");

    // Its own files, at the paths the HTML refers to them by.
    let css = client
        .get(format!("{}/style.css", server.url))
        .send()
        .await
        .expect("the stylesheet answers");
    assert_eq!(css.status(), reqwest::StatusCode::OK);
    assert!(
        css.headers()[reqwest::header::CONTENT_TYPE]
            .to_str()
            .unwrap_or_default()
            .starts_with("text/css")
    );

    let module = client
        .get(format!("{}/src/swarm.js", server.url))
        .send()
        .await
        .expect("a module answers");
    assert_eq!(module.status(), reqwest::StatusCode::OK);

    // A module the page does not carry has no reason to answer.
    let absent = client
        .get(format!("{}/src/hud.js", server.url))
        .send()
        .await
        .expect("the request answers");
    assert_eq!(absent.status(), reqwest::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn whoami_names_the_pusher() {
    let server = server().await;
    let who: serde_json::Value = reqwest::Client::new()
        .get(format!("{}/api/whoami", server.url))
        .bearer_auth(&server.token)
        .send()
        .await
        .expect("whoami")
        .json()
        .await
        .expect("a whoami answers in JSON");
    assert_eq!(who["sub"], "sub-simon");
    assert_eq!(who["name"], "simon");
}
