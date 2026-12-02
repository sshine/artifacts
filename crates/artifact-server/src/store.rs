//! Artifact files on disk, and the one unsafe operation around them made safe.
//!
//! The database is the authority on ownership; this is the authority on bytes.
//! A push stages into a sibling of its target and renames into place, so a
//! half-written artifact is a temp directory the next push sweeps up, never a
//! URL that serves half of what its row promises.

use std::path::{Component, Path, PathBuf};

use artifact_common::is_slug;
use tokio::fs;
use tokio_util::io::ReaderStream;

use crate::Error;

#[derive(Debug, thiserror::Error)]
#[error("{raw:?} cannot be a path inside an artifact")]
pub struct UnsafePath {
    raw: String,
}

/// Accepts a client-supplied relative path, or refuses it.
///
/// Upload and fetch both pass through here, which is what makes traversal a
/// property the two cannot disagree about: the bytes a client may place are
/// exactly the bytes it may read back.
pub fn safe_rel_path(raw: &str) -> Result<PathBuf, UnsafePath> {
    if raw.is_empty() || raw.starts_with('/') {
        return Err(UnsafePath {
            raw: raw.to_owned(),
        });
    }
    // Judged on the raw text before Path::components() gets a chance to drop
    // the shorthand: "a/./b" reads back as "a/b" from the components iterator,
    // and a sanitiser that accepts one spelling of ".." must not get the chance
    // to accept a spelling of "." it never sees.
    if raw
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return Err(UnsafePath {
            raw: raw.to_owned(),
        });
    }
    let mut out = PathBuf::new();
    for component in Path::new(raw).components() {
        match component {
            Component::Normal(part) => {
                // NUL cannot appear in a path on this side either, and a backslash
                // is a filename character only on the platform none of this runs
                // on — refusing it keeps a client from smuggling a separator the
                // sanitiser never sees.
                let text = part.to_string_lossy();
                if text.contains('\0') || text.contains('\\') || text.len() > 255 {
                    return Err(UnsafePath {
                        raw: raw.to_owned(),
                    });
                }
                out.push(part);
            }
            // "." is harmless but "a/./../b" must be judged whole, and accepting
            // one shorthand means auditing every combination of them.
            _ => {
                return Err(UnsafePath {
                    raw: raw.to_owned(),
                });
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(UnsafePath {
            raw: raw.to_owned(),
        });
    }
    Ok(out)
}

/// The entry file a URL without a path serves, when the artifact brought one.
const INDEX: &str = "index.html";

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn artifact_dir(&self, owner: &str, name: &str) -> PathBuf {
        // Slugs, checked at the API edge, so a path here is never assembled from
        // characters a client picked freely.
        debug_assert!(is_slug(owner) && is_slug(name));
        self.root.join("artifacts").join(owner).join(name)
    }

    /// A directory a push assembles itself in, swept up if it never commits.
    pub async fn stage(&self) -> Result<tempfile::TempDir, Error> {
        let staging = self.root.join("staging");
        fs::create_dir_all(&staging).await?;
        // TempDir, so a failed push cleans itself up by going out of scope even
        // when the failure is an HTTP error rather than an exception path.
        let dir = tempfile::tempdir_in(&staging)?;
        Ok(dir)
    }

    /// Moves a staged directory to its target, replacing what is there on force.
    ///
    /// Remove-then-rename rather than swap: two pushes racing the same name both
    /// succeed and one of them simply arrives last, which is what an override
    /// means anyway.
    pub async fn commit(
        &self,
        staged: &Path,
        owner: &str,
        name: &str,
        force: bool,
    ) -> Result<(), Error> {
        let target = self.artifact_dir(owner, name);
        if fs::try_exists(&target).await? && !force {
            return Err(Error::Conflict(format!(
                "{owner}/{name} already exists; pass --force to override it"
            )));
        }
        if force {
            if let Err(source) = fs::remove_dir_all(&target).await {
                // The first override of a name that exists as a file rather than
                // a directory, or the directory simply not being there yet.
                if source.kind() != std::io::ErrorKind::NotFound {
                    return Err(source.into());
                }
            }
        }
        fs::create_dir_all(target.parent().ok_or_else(|| Error::Storage {
            source: std::io::Error::other("no parent above the artifact root"),
        })?)
        .await?;
        fs::rename(staged, &target).await?;
        Ok(())
    }

    /// Whether the artifact has an entry file to serve at its own URL.
    pub async fn has_index(&self, owner: &str, name: &str) -> bool {
        fs::try_exists(self.artifact_dir(owner, name).join(INDEX))
            .await
            .is_ok_and(|yes| yes)
    }

    /// Every file in the artifact, as slash-separated paths.
    pub async fn list(&self, owner: &str, name: &str) -> Result<Option<Vec<String>>, Error> {
        let root = self.artifact_dir(owner, name);
        if !fs::try_exists(&root).await? {
            return Ok(None);
        }
        let mut files = Vec::new();
        collect_files(&root, &root, &mut files).await?;
        files.sort();
        Ok(Some(files))
    }

    /// Opens one file for streaming, with the content type it would be served as.
    pub async fn open(
        &self,
        owner: &str,
        name: &str,
        rel: &Path,
    ) -> Result<Option<(fs::File, &'static str)>, Error> {
        let path = self.artifact_dir(owner, name).join(rel);
        match fs::File::open(&path).await {
            Ok(file) => Ok(Some((
                file,
                mime_guess::from_path(rel)
                    .first_raw()
                    .unwrap_or("application/octet-stream"),
            ))),
            // A directory, a missing file, a permission: all of these are the
            // same answer to whoever asked for the URL.
            Err(_) => Ok(None),
        }
    }

    /// Can the process write where it is about to be asked to.
    pub async fn probe(&self) -> Result<(), Error> {
        let probe = self.root.join(".probe");
        fs::write(&probe, b"").await?;
        fs::remove_file(&probe).await?;
        Ok(())
    }
}

/// Collects files under `dir` as paths relative to `root`.
async fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), Error> {
    let mut entries = fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_dir() {
            Box::pin(collect_files(root, &path, out)).await?;
        } else {
            let rel = path.strip_prefix(root).map_err(|source| Error::Storage {
                source: std::io::Error::other(source.to_string()),
            })?;
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// A streamed file body, for serving with.
pub fn file_body(file: fs::File) -> axum::body::Body {
    axum::body::Body::from_stream(ReaderStream::new(file))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn plain_relative_paths_pass() {
        assert_eq!(
            safe_rel_path("index.html").expect("plain"),
            Path::new("index.html")
        );
        assert_eq!(
            safe_rel_path("assets/app.js").expect("nested"),
            Path::new("assets/app.js")
        );
    }

    #[test]
    fn traversal_and_absolute_paths_are_refused() {
        for raw in [
            "",
            "/etc/passwd",
            "../escape",
            "a/../../escape",
            "a/./b",
            "back\\slash",
            "niul\0",
        ] {
            assert!(safe_rel_path(raw).is_err(), "{raw:?}");
        }
    }
}
