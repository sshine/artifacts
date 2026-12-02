//! What a push carries: turning a path on disk into the parts of an artifact.

use std::path::{Path, PathBuf};

use artifact_common::slugify;
use walkdir::WalkDir;

#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    #[error("{path:?} is not a file or a directory")]
    NotAPath { path: PathBuf },

    #[error("{path:?} cannot be read: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// A push ready to happen: the name it will go under, and its files.
pub struct Collected {
    pub name: Option<String>,
    pub files: Vec<(String, PathBuf)>,
}

/// Gathers a file or a directory tree into uploadable parts.
///
/// Hidden entries are skipped whole: a `.git` or `.DS_Store` inside an artifact
/// directory is scaffolding, not content, and the artifact that shipped them
/// would be the artifact that leaked something it never meant to carry.
pub fn collect(path: &Path) -> Result<Collected, CollectError> {
    let meta = std::fs::metadata(path).map_err(|source| CollectError::Read {
        path: path.to_owned(),
        source,
    })?;

    if meta.is_file() {
        let file_name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        // A single file keeps its stem as the name rather than the whole
        // filename: "demo.html" going up as "demo", not "demo-html".
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .as_deref()
            .and_then(slugify);
        return Ok(Collected {
            name,
            files: vec![(file_name, path.to_owned())],
        });
    }

    if !meta.is_dir() {
        return Err(CollectError::NotAPath {
            path: path.to_owned(),
        });
    }

    let mut files = Vec::new();
    for entry in WalkDir::new(path)
        .min_depth(1)
        .into_iter()
        .filter_entry(|entry| !is_hidden(entry))
    {
        let entry = entry.map_err(|source| CollectError::Read {
            path: path.to_owned(),
            // WalkDir's error can be a symlink loop with no I/O cause at all;
            // its message is what matters either way.
            source: std::io::Error::other(source.to_string()),
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(path)
            .map_err(|source| CollectError::Read {
                path: entry.path().to_owned(),
                source: std::io::Error::other(source.to_string()),
            })?
            .to_string_lossy()
            .replace('\\', "/");
        files.push((rel, entry.into_path()));
    }

    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .as_deref()
        .and_then(slugify);

    Ok(Collected { name, files })
}

fn is_hidden(entry: &walkdir::DirEntry) -> bool {
    entry
        .file_name()
        .to_str()
        .is_some_and(|name| name.starts_with('.'))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn a_directory_becomes_its_files_and_a_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("Blop Pen");
        std::fs::create_dir_all(root.join("assets")).expect("mkdir");
        std::fs::write(root.join("index.html"), "<html></html>").expect("write");
        std::fs::write(root.join("assets").join("app.js"), "").expect("write");
        std::fs::write(root.join(".DS_Store"), "").expect("write");

        let collected = collect(&root).expect("collect");
        assert_eq!(collected.name.as_deref(), Some("blop-pen"));
        let mut rels: Vec<_> = collected.files.iter().map(|(rel, _)| rel.clone()).collect();
        rels.sort();
        assert_eq!(
            rels,
            vec!["assets/app.js".to_owned(), "index.html".to_owned()]
        );
    }

    #[test]
    fn a_single_file_keeps_only_its_stem_as_the_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("My Art.html");
        std::fs::write(&file, "<html></html>").expect("write");

        let collected = collect(&file).expect("collect");
        assert_eq!(collected.name.as_deref(), Some("my-art"));
        assert_eq!(collected.files.len(), 1);
        assert_eq!(collected.files[0].0, "My Art.html");
    }
}
