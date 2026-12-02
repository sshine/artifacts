//! The probe listener.
//!
//! A second port rather than a path on the public one: the probes must answer
//! whether or not the public listener's body limits and tracing are in the way,
//! and /readyz touches the volume, which is not something to route from the
//! internet.

use axum::{http::StatusCode, routing::get, Json, Router};
use serde_json::json;

use crate::{db::Db, store::Store};

#[derive(Clone)]
pub struct Health {
    db: Db,
    store: Store,
}

impl Health {
    pub fn new(db: Db, store: Store) -> Self {
        Self { db, store }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/healthz", get(alive))
            .route("/readyz", get(ready))
            .with_state(self)
    }
}

/// Is the process running.
///
/// Touches nothing. A liveness probe that queries the database turns a blip into
/// a crash loop, which is a worse outage than the one it was watching for.
async fn alive() -> &'static str {
    "ok\n"
}

/// Can the process serve.
///
/// Both dependencies, named individually in the body: a full volume and a locked
/// database look identical from outside, and the first otherwise shows up as
/// pushes that mysteriously fail.
async fn ready(
    axum::extract::State(health): axum::extract::State<Health>,
) -> (StatusCode, Json<serde_json::Value>) {
    let database = health.db.probe().await.err().map(|e| e.to_string());
    let storage = health.store.probe().await.err().map(|e| e.to_string());

    let status = if database.is_none() && storage.is_none() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (
        status,
        Json(json!({
            "database": database.map_or_else(|| json!("ok"), serde_json::Value::String),
            "storage": storage.map_or_else(|| json!("ok"), serde_json::Value::String),
        })),
    )
}
