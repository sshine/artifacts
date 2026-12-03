//! The public listener: the authenticated API and the pages and files around it.

use std::{ops::Deref, sync::Arc};

use artifact_common::{
    ApiError, ArtifactList, ArtifactSummary, PatchVisibility, PushAccepted, Visibility, Whoami,
    is_slug,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Multipart, Path, State},
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
    routing::{get, patch},
};
use chrono::Utc;

use crate::{
    Error,
    auth::{Auth, AuthError, Identity},
    db::Db,
    front, pages, safe_rel_path,
    store::{Store, file_body},
};

/// Everything a handler touches, shared by cheap clones.
pub struct AppState {
    pub(crate) db: Db,
    pub(crate) store: Store,
    pub(crate) auth: Auth,
    pub(crate) base_url: String,
    /// The multipart ceiling. One request carries a whole artifact directory,
    /// so this bounds the artifact rather than any single file in it.
    pub(crate) max_body_bytes: usize,
}

impl AppState {
    /// Assembles the state, in one place because the fields are private to
    /// this module and a test outside it still has to be able to build one.
    pub fn new(db: Db, store: Store, auth: Auth, base_url: String, max_body_bytes: usize) -> Self {
        Self {
            db,
            store,
            auth,
            base_url,
            max_body_bytes,
        }
    }
}

#[derive(Clone)]
pub struct SharedState(Arc<AppState>);

impl Deref for SharedState {
    type Target = AppState;
    fn deref(&self) -> &AppState {
        &self.0
    }
}

pub fn router(state: AppState) -> Router {
    let state = SharedState(Arc::new(state));
    // Read before the state moves into the router: the limit is a property of
    // the whole public listener, set once here rather than per route.
    let max_body_bytes = state.max_body_bytes;

    Router::new()
        .route("/", get(index))
        .route("/style.css", get(front_style))
        .route("/src/{file}", get(front_module))
        .route("/a/{owner}", get(owner_page))
        // The trailing-slash spelling people type and paste. Artifact URLs need
        // their slash for relative references; this page's links are absolute,
        // so both spellings can answer instead of one redirecting to the other.
        .route("/a/{owner}/", get(owner_page))
        .route("/a/{owner}/{name}", get(artifact_entry))
        .route("/a/{owner}/{name}/", get(artifact_root))
        .route("/a/{owner}/{name}/{*rest}", get(artifact_file))
        .route("/api/whoami", get(whoami))
        .route("/api/artifacts", get(list_mine).post(upload))
        .route(
            "/api/artifacts/{name}",
            patch(set_visibility).delete(retract),
        )
        .with_state(state)
        .layer(DefaultBodyLimit::max(max_body_bytes))
}

/// An identity whose token this request's server already validated.
///
/// An extractor rather than a middleware, so the wait for the provider's key
/// set lives where the framework can await it, and so a handler that needs the
/// raw token for userinfo says so by asking for it.
pub struct Authed {
    pub identity: Identity,
    token: String,
}

impl FromRequestParts<SharedState> for Authed {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &SharedState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer(&parts.headers).ok_or_else(unauthorized)?.to_owned();
        let identity = state
            .auth
            .validate(&token)
            .await
            .map_err(unauthorized_with)?;
        Ok(Self { identity, token })
    }
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(ApiError::new("a valid bearer token is required")),
    )
        .into_response()
}

/// The 401 that explains itself: an expired token reads as expired to whoever
/// is holding it, which is the difference between `artifact login` and a bug report.
fn unauthorized_with(source: AuthError) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(ApiError::new(auth_message(&source))),
    )
        .into_response()
}

/// What an auth failure reads as to the client that caused it.
fn auth_message(source: &AuthError) -> String {
    match source {
        AuthError::NoName => "the token's subject has no username this server can use".to_owned(),
        other => format!("the identity provider said: {other}"),
    }
}

/// The `Authorization: Bearer …` payload, if the header is one.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

// --- API -----------------------------------------------------------------------

/// `GET /api/whoami`
async fn whoami(State(state): State<SharedState>, authed: Authed) -> Result<Json<Whoami>, Error> {
    let name = state
        .auth
        .owner_name(&authed.token, &authed.identity.sub)
        .await
        .map_err(|source| Error::Unauthorized(auth_message(&source)))?;
    Ok(Json(Whoami {
        sub: authed.identity.sub,
        name,
    }))
}

/// `POST /api/artifacts`: a multipart push.
///
/// The parts are `name`, an optional `force`, and any number of `file` parts
/// whose filenames are the files' paths inside the artifact.
async fn upload(
    State(state): State<SharedState>,
    authed: Authed,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<PushAccepted>), Error> {
    let mut name: Option<String> = None;
    let mut force = false;
    let mut files = 0usize;

    let staged = state.store.stage().await?;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|source| Error::BadRequest(source.to_string()))?
    {
        match field.name() {
            Some("name") => {
                let text = read_text(field).await?;
                if !is_slug(&text) {
                    return Err(Error::BadRequest(format!(
                        "{text:?} is not a valid artifact name: lowercase letters, digits and dashes"
                    )));
                }
                name = Some(text);
            }
            Some("force") => {
                force = read_text(field).await? == "true";
            }
            Some("file") => {
                let file_name = field.file_name().map(str::to_owned).ok_or_else(|| {
                    Error::BadRequest("a file part without a filename".to_owned())
                })?;
                let rel = safe_rel_path(&file_name)
                    .map_err(|source| Error::BadRequest(source.to_string()))?;
                let target = staged.path().join(&rel);
                if let Some(parent) = target.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                let mut file = tokio::fs::File::create(&target).await?;
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|source| Error::BadRequest(source.to_string()))?
                {
                    use tokio::io::AsyncWriteExt;
                    file.write_all(&chunk).await?;
                }
                files += 1;
            }
            _ => {
                // An unknown part is a client this server has not met yet; reading
                // and dropping it keeps the multipart stream in step.
                while field
                    .chunk()
                    .await
                    .map_err(|source| Error::BadRequest(source.to_string()))?
                    .is_some()
                {}
            }
        }
    }

    let name = name.ok_or_else(|| Error::BadRequest("no name part".to_owned()))?;
    if files == 0 {
        return Err(Error::BadRequest("no file parts".to_owned()));
    }
    let owner = state
        .auth
        .owner_name(&authed.token, &authed.identity.sub)
        .await
        .map_err(|source| Error::Unauthorized(auth_message(&source)))?;

    // A retracted artifact is a name back on the market: pushing under it
    // revives rather than conflicts, or retract would be a delete with extra
    // steps rather than the take-back it is meant to be.
    let revived = state
        .db
        .get_mine(&authed.identity.sub, &name)
        .await?
        .is_some_and(|row| row.retracted);
    let force = force || revived;

    // The staged directory hands its path to commit and is dropped after, which
    // is what cleans up on every failure between here and the rename.
    state
        .store
        .commit(staged.path(), &owner, &name, force)
        .await?;
    let row = state
        .db
        .upsert(&authed.identity.sub, &owner, &name, Utc::now())
        .await?;
    let summary = ArtifactSummary::from(row);
    // path() carries its own leading slash, and the entry URL ends with the
    // slash its relative references are resolved against.
    let url = format!(
        "{}{}/",
        state.base_url.trim_end_matches('/'),
        summary.path()
    );

    Ok((
        StatusCode::CREATED,
        Json(PushAccepted {
            name: summary.name,
            owner: summary.owner,
            url,
            visibility: summary.visibility,
            retracted: summary.retracted,
        }),
    ))
}

/// Reads one small text part to its end.
async fn read_text(field: axum::extract::multipart::Field<'_>) -> Result<String, Error> {
    field
        .text()
        .await
        .map_err(|source| Error::BadRequest(source.to_string()))
}

/// `GET /api/artifacts`: the caller's own artifacts, retracted ones included.
async fn list_mine(
    State(state): State<SharedState>,
    authed: Authed,
) -> Result<Json<ArtifactList>, Error> {
    let rows = state.db.list_mine(&authed.identity.sub).await?;
    Ok(Json(ArtifactList {
        artifacts: rows.into_iter().map(ArtifactSummary::from).collect(),
    }))
}

/// `PATCH /api/artifacts/{name}`
async fn set_visibility(
    State(state): State<SharedState>,
    authed: Authed,
    Path(name): Path<String>,
    Json(patch): Json<PatchVisibility>,
) -> Result<Json<ArtifactSummary>, Error> {
    if !is_slug(&name) {
        return Err(Error::BadRequest(format!(
            "{name:?} is not a valid artifact name"
        )));
    }
    let found = state
        .db
        .set_visibility(&authed.identity.sub, &name, patch.visibility, Utc::now())
        .await?;
    if !found {
        return Err(Error::NotFound);
    }
    let row = state
        .db
        .get_mine(&authed.identity.sub, &name)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(Json(ArtifactSummary::from(row)))
}

/// `DELETE /api/artifacts/{name}`: retract, not erase.
async fn retract(
    State(state): State<SharedState>,
    authed: Authed,
    Path(name): Path<String>,
) -> Result<Json<ArtifactSummary>, Error> {
    if !is_slug(&name) {
        return Err(Error::BadRequest(format!(
            "{name:?} is not a valid artifact name"
        )));
    }
    let found = state
        .db
        .set_retracted(&authed.identity.sub, &name, true, Utc::now())
        .await?;
    if !found {
        return Err(Error::NotFound);
    }
    let row = state
        .db
        .get_mine(&authed.identity.sub, &name)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(Json(ArtifactSummary::from(row)))
}

// --- pages and files --------------------------------------------------------------

/// `/`: the animation. The bin explains itself nowhere on purpose — the people
/// this page is for have already been sent a link to what they came for, and
/// everyone else is looking at something they were meant to see.
async fn index() -> Response {
    serve_asset(front::INDEX, "text/html")
}

/// `/style.css`
async fn front_style() -> Result<Response, Error> {
    front::asset("style.css")
        .map(|(body, mime)| serve_asset(body, mime))
        .ok_or(Error::NotFound)
}

/// `/src/{file}`: one of the animation's own modules, or nothing.
async fn front_module(Path(file): Path<String>) -> Result<Response, Error> {
    front::asset(&format!("src/{file}"))
        .map(|(body, mime)| serve_asset(body, mime))
        .ok_or(Error::NotFound)
}

/// A page of the server's own, sent as-is.
fn serve_asset(body: &'static str, mime: &'static str) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, mime),
            // The server's own pages, same rule as the files it serves.
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}

/// `/a/{owner}` and `/a/{owner}/`
async fn owner_page(
    State(state): State<SharedState>,
    Path(owner): Path<String>,
) -> Result<Response, Error> {
    if !is_slug(&owner) {
        return Err(Error::NotFound);
    }
    let rows = state.db.list_public_by_owner(&owner).await?;
    Ok(pages::owner(&owner, &summaries(rows)).into_response())
}

/// `/a/{owner}/{name}`: the slashless spelling, sent where its files' relative
/// references need it to be.
async fn artifact_entry(Path((owner, name)): Path<(String, String)>) -> Redirect {
    Redirect::permanent(&format!("/a/{owner}/{name}/"))
}

/// `/a/{owner}/{name}/`: the entry file, or the listing when there is none.
async fn artifact_root(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Path((owner, name)): Path<(String, String)>,
) -> Result<Response, Error> {
    serve_artifact(state, headers, owner, name, "").await
}

/// `/a/{owner}/{name}/{*rest}`
async fn artifact_file(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Path((owner, name, rest)): Path<(String, String, String)>,
) -> Result<Response, Error> {
    serve_artifact(state, headers, owner, name, &rest).await
}

fn summaries(rows: Vec<crate::db::ArtifactRow>) -> Vec<ArtifactSummary> {
    rows.into_iter().map(ArtifactSummary::from).collect()
}

/// The serving half: what a URL under `/a/` answers with, and to whom.
///
/// A private artifact answers nothing to nobody but its owner — 404 rather than
/// 401, because whether an artifact exists is itself the thing its owner chose
/// not to publish.
async fn serve_artifact(
    state: SharedState,
    headers: HeaderMap,
    owner: String,
    name: String,
    rest: &str,
) -> Result<Response, Error> {
    if !is_slug(&owner) || !is_slug(&name) {
        return Err(Error::NotFound);
    }

    let Some(row) = state.db.get_by_owner_name(&owner, &name).await? else {
        return Err(Error::NotFound);
    };
    if row.retracted {
        return Err(Error::NotFound);
    }
    if row.visibility == Visibility::Private.as_str() {
        let allowed = match bearer(&headers) {
            Some(token) => match state.auth.validate(token).await {
                Ok(ident) => ident.sub == row.owner_sub,
                Err(_) => false,
            },
            None => false,
        };
        if !allowed {
            return Err(Error::NotFound);
        }
    }

    if rest.is_empty() {
        if state.store.has_index(&owner, &name).await {
            return serve_file(state, owner, name, "index.html").await;
        }
        let files = state.store.list(&owner, &name).await?.unwrap_or_default();
        return Ok(pages::files(&owner, &name, &files).into_response());
    }

    serve_file(state, owner, name, rest).await
}

/// Streams one file out of one artifact.
async fn serve_file(
    state: SharedState,
    owner: String,
    name: String,
    rest: &str,
) -> Result<Response, Error> {
    let rel = safe_rel_path(rest).map_err(|_| Error::NotFound)?;
    let Some((file, content_type)) = state.store.open(&owner, &name, &rel).await? else {
        return Err(Error::NotFound);
    };

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            // Artifacts are other people's HTML; the header keeps a mis-sniffed
            // file from executing as one.
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        file_body(file),
    )
        .into_response())
}
