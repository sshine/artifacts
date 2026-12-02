//! The artifact.shine.town server: an artifact bin behind OIDC.
//!
//! The pieces, and why there are this many:
//!
//! - [`db`]: ownership and visibility, in SQLite on the same volume as the files.
//! - [`store`]: the files themselves, staged and renamed into place.
//! - [`auth`]: what a bearer token is worth, asked of the issuer's own key set.
//! - [`http`]: the API a push speaks, and the pages a browser gets.
//! - [`health`]: the probes, on a port the internet cannot reach.
//!
//! Retract is a state rather than a delete because an artifact's URL is quoted in
//! chats and read by agents; taking one back has to be reversible by pushing
//! again, and the files stay on the volume until that happens.

pub mod auth;
pub mod cli;
pub mod db;
pub mod error;
pub mod front;
pub mod health;
pub mod http;
pub mod pages;
pub mod store;

// Re-exported at the root because every module's failure vocabulary is one of
// these two, and `crate::Error` reads better than `crate::error::Error` at every
// use site.
pub use error::{Error, StartupError};
pub use store::safe_rel_path;

use cli::{Args, Command};
use http::AppState;
use store::Store;

use crate::db::Db;

pub async fn run(args: Args) -> Result<(), StartupError> {
    let Command::Serve(serve) = args.command;

    // The parse-level checks the chart's CI runs; everything past this point
    // opens sockets, so this is as far as --check-config may go.
    serve.validate()?;
    if args.check_config {
        return Ok(());
    }

    let data_dir = serve.data_dir.clone();
    tokio::fs::create_dir_all(&data_dir)
        .await
        .map_err(|source| StartupError::DataDir { source })?;

    let db = Db::open(&data_dir)
        .await
        .map_err(|source| StartupError::Database { source })?;

    let auth = auth::Auth::discover(
        &serve.oidc_issuer,
        &serve.oidc_audience,
        reqwest::Client::new(),
    )
    .await
    .map_err(|source| StartupError::Oidc { source })?;

    let state = AppState {
        db: db.clone(),
        store: Store::new(data_dir.clone()),
        auth,
        base_url: serve.base_url.clone(),
        max_body_bytes: serve.max_body_bytes,
    };

    let health_listener = tokio::net::TcpListener::bind(serve.health_bind)
        .await
        .map_err(|source| StartupError::Bind { source })?;
    let public_listener = tokio::net::TcpListener::bind(serve.bind)
        .await
        .map_err(|source| StartupError::Bind { source })?;

    tracing::info!(
        "artifact serving on {}, health on {}",
        serve.bind,
        serve.health_bind
    );

    // The health listener outlives nothing: its readiness says the same things
    // about the shared state, and a dropped probe port is a pod that never goes
    // ready.
    let health = tokio::spawn(async move {
        let result = axum::serve(
            health_listener,
            health::Health::new(db, Store::new(data_dir)).router(),
        )
        .await;
        if let Err(source) = result {
            tracing::error!("health listener failed: {source}");
        }
    });

    let app = http::router(state);
    axum::serve(public_listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|source| StartupError::Serve { source })?;

    health.abort();
    Ok(())
}

/// Resolves when the process is asked to stop.
///
/// The graceful wait for in-flight requests is hyper's, started the moment this
/// resolves; a deployment that wants it bounded sends SIGKILL after its own
/// grace period, which is the terminationGracePeriodSeconds the chart sets above
/// the body limit an upload can still be inside.
async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => stream.recv().await,
            Err(_) => std::future::pending::<Option<()>>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<Option<()>>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutting down");
}
