//! Artifact metadata in SQLite, and the pool it lives behind.
//!
//! Runtime-checked queries rather than the `query!` macros: a `query!` against
//! SQLite wants a database at macro-expansion time, which would trade the six
//! statements here for an offline cache and a `sqlx prepare` step that nothing
//! else in the workspace needs.

use std::path::Path;

use artifact_common::{ArtifactSummary, Visibility};
use chrono::{DateTime, Utc};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

use crate::Error;

#[derive(Debug, sqlx::FromRow)]
pub struct ArtifactRow {
    pub owner_sub: String,
    pub owner_name: String,
    pub name: String,
    pub visibility: String,
    pub retracted: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<ArtifactRow> for ArtifactSummary {
    fn from(row: ArtifactRow) -> Self {
        // The schema check constrains visibility to these two values, so a row
        // that is neither is a database this code did not write.
        let visibility = Visibility::parse(&row.visibility).unwrap_or(Visibility::Public);
        Self {
            owner_sub: row.owner_sub,
            owner: row.owner_name,
            name: row.name,
            visibility,
            retracted: row.retracted,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
        }
    }
}

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Opens the database that lives in the data directory, applying migrations.
    ///
    /// One replica and one writer, so migrating here rather than from an init
    /// container is the simpler contract with the chart.
    pub async fn open(data_dir: &Path) -> Result<Self, sqlx::Error> {
        let options = SqliteConnectOptions::new()
            .filename(data_dir.join("artifact.db"))
            .create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    /// Can the process reach the database.
    pub async fn probe(&self) -> Result<(), sqlx::Error> {
        sqlx::query("select 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Writes a push: a new row, or an existing one updated in place.
    ///
    /// An override keeps its visibility and un-retracts, which is the property the
    /// CLI's `--force` promises: replacing the files does not silently re-publish
    /// something its owner had taken back or made private.
    pub async fn upsert(
        &self,
        owner_sub: &str,
        owner_name: &str,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<ArtifactRow, Error> {
        sqlx::query(
            "insert into artifacts (owner_sub, owner_name, name, visibility, retracted, created_at, updated_at)
             values (?1, ?2, ?3, 'public', 0, ?4, ?4)
             on conflict (owner_sub, name) do update set
               owner_name = ?2,
               retracted = 0,
               updated_at = ?4",
        )
        .bind(owner_sub)
        .bind(owner_name)
        .bind(name)
        .bind(now)
        .execute(&self.pool)
        .await?;

        // The upsert cannot see its own result, and the response needs the
        // visibility the row ended up with, so read it back either way.
        self.get_mine(owner_sub, name)
            .await?
            .ok_or(Error::Conflict("the artifact vanished mid-push".to_owned()))
    }

    /// The artifact this subject owns under this name, retracted or not.
    pub async fn get_mine(
        &self,
        owner_sub: &str,
        name: &str,
    ) -> Result<Option<ArtifactRow>, Error> {
        sqlx::query_as::<_, ArtifactRow>(
            "select owner_sub, owner_name, name, visibility, retracted, created_at, updated_at
             from artifacts where owner_sub = ?1 and name = ?2",
        )
        .bind(owner_sub)
        .bind(name)
        .fetch_optional(&self.pool)
        .await
        .map_err(Error::from)
    }

    /// The artifact an URL names, resolved by owner name.
    pub async fn get_by_owner_name(
        &self,
        owner_name: &str,
        name: &str,
    ) -> Result<Option<ArtifactRow>, Error> {
        sqlx::query_as::<_, ArtifactRow>(
            "select owner_sub, owner_name, name, visibility, retracted, created_at, updated_at
             from artifacts where owner_name = ?1 and name = ?2",
        )
        .bind(owner_name)
        .bind(name)
        .fetch_optional(&self.pool)
        .await
        .map_err(Error::from)
    }

    /// Everything one subject has pushed, retracted ones last.
    pub async fn list_mine(&self, owner_sub: &str) -> Result<Vec<ArtifactRow>, Error> {
        sqlx::query_as::<_, ArtifactRow>(
            "select owner_sub, owner_name, name, visibility, retracted, created_at, updated_at
             from artifacts where owner_sub = ?1
             order by retracted, updated_at desc",
        )
        .bind(owner_sub)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::from)
    }

    /// The front page: recent public artifacts, whoever owns them.
    pub async fn list_public_recent(&self, limit: i64) -> Result<Vec<ArtifactRow>, Error> {
        sqlx::query_as::<_, ArtifactRow>(
            "select owner_sub, owner_name, name, visibility, retracted, created_at, updated_at
             from artifacts where visibility = 'public' and retracted = 0
             order by updated_at desc limit ?1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::from)
    }

    /// One owner's public artifacts, as their page lists them.
    pub async fn list_public_by_owner(&self, owner_name: &str) -> Result<Vec<ArtifactRow>, Error> {
        sqlx::query_as::<_, ArtifactRow>(
            "select owner_sub, owner_name, name, visibility, retracted, created_at, updated_at
             from artifacts where owner_name = ?1 and visibility = 'public' and retracted = 0
             order by updated_at desc",
        )
        .bind(owner_name)
        .fetch_all(&self.pool)
        .await
        .map_err(Error::from)
    }

    /// Sets visibility where this subject owns the name.
    ///
    /// `false` means the name is not theirs (or never was), which reads as absent
    /// to the caller: a patch on someone else's artifact must not tell the caller
    /// that the other person's artifact exists.
    pub async fn set_visibility(
        &self,
        owner_sub: &str,
        name: &str,
        visibility: Visibility,
        now: DateTime<Utc>,
    ) -> Result<bool, Error> {
        let result = sqlx::query(
            "update artifacts set visibility = ?3, updated_at = ?4
             where owner_sub = ?1 and name = ?2",
        )
        .bind(owner_sub)
        .bind(name)
        .bind(visibility.as_str())
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Retracts (or, on a future CLI word, restores) where this subject owns the name.
    pub async fn set_retracted(
        &self,
        owner_sub: &str,
        name: &str,
        retracted: bool,
        now: DateTime<Utc>,
    ) -> Result<bool, Error> {
        let result = sqlx::query(
            "update artifacts set retracted = ?3, updated_at = ?4
             where owner_sub = ?1 and name = ?2",
        )
        .bind(owner_sub)
        .bind(name)
        .bind(retracted)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    /// The database plus the directory it lives in: a TempDir dropped too early
    /// deletes the file out from under the pool, which surfaces as a confusing
    /// "unable to open database file" rather than as anything about scopes.
    async fn db() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = Db::open(dir.path()).await.expect("open");
        (dir, db)
    }

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    #[tokio::test]
    async fn a_push_creates_and_an_override_updates() {
        let (_dir, db) = db().await;
        let first = db.upsert("sub", "simon", "art", now()).await.expect("push");
        assert!(!first.retracted);
        assert_eq!(first.visibility, "public");

        db.set_visibility("sub", "art", Visibility::Private, now())
            .await
            .expect("visibility");

        let second = db
            .upsert("sub", "simon", "art", now())
            .await
            .expect("override");
        // The override keeps the owner's earlier choice of visibility.
        assert_eq!(second.visibility, "private");
        // And a retracted artifact un-retracts on push.
        db.set_retracted("sub", "art", true, now())
            .await
            .expect("retract");
        let third = db
            .upsert("sub", "simon", "art", now())
            .await
            .expect("re-push");
        assert!(!third.retracted);
    }

    #[tokio::test]
    async fn one_owner_name_cannot_be_two_subjects() {
        let (_dir, db) = db().await;
        db.upsert("sub-a", "simon", "art", now())
            .await
            .expect("push");
        let err = db
            .upsert("sub-b", "simon", "art", now())
            .await
            .expect_err("the owner name is taken");
        assert!(
            matches!(err, Error::Conflict(_)),
            "a second subject claiming the name should conflict, got {err:?}"
        );
    }

    #[tokio::test]
    async fn another_subjects_artifact_is_invisible_to_mine() {
        let (_dir, db) = db().await;
        db.upsert("sub-a", "simon", "art", now())
            .await
            .expect("push");
        assert!(db.get_mine("sub-b", "art").await.expect("get").is_none());
    }
}
