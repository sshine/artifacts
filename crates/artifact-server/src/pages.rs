//! The three HTML pages a browser sees.
//!
//! Everything here is links and labels, so maud's escaping is the whole story:
//! an artifact owner's display name never needs to be trusted.

use artifact_common::ArtifactSummary;
use chrono::{DateTime, Utc};
use maud::{Markup, html};

fn layout(title: &str, body: Markup) -> Markup {
    html! {
        (maud::DOCTYPE)
        html {
            head {
                meta charset="utf-8";
                title { (title) }
                style {
                    "body { font-family: system-ui, sans-serif; max-width: 40em; margin: 2em auto; padding: 0 1em; color: #111 }"
                    "h1 { font-size: 1.4em }"
                    "li { margin: 0.3em 0 }"
                    ".when { color: #666; font-size: 0.85em }"
                }
            }
            body { (body) }
        }
    }
}

/// A timestamp as the pages show it.
fn when(time: &str) -> String {
    DateTime::parse_from_rfc3339(time)
        .map(|parsed| {
            parsed
                .with_timezone(&Utc)
                .format("%Y-%m-%d %H:%M UTC")
                .to_string()
        })
        // Unparseable stays as-is rather than vanishing: the string came from the
        // database, where it is the same truth the API reports.
        .unwrap_or_else(|_| time.to_owned())
}

fn artifact_list(artifacts: &[ArtifactSummary]) -> Markup {
    html! {
        ul {
            @for artifact in artifacts {
                li {
                    a href=(artifact.path() + "/") { (artifact.owner) " / " (artifact.name) }
                    " "
                    span.when { (when(&artifact.updated_at)) }
                }
            }
        }
    }
}

/// `/`: what has been pushed lately, whoever pushed it.
pub fn index(artifacts: &[ArtifactSummary]) -> Markup {
    layout(
        "artifact",
        html! {
            h1 { "artifact" }
            p {
                "A bin for self-contained HTML artifacts. Push a file or a directory
                 with the "
                code { "artifact" }
                " CLI; what is public is listed here."
            }
            (artifact_list(artifacts))
        },
    )
}

/// `/a/{owner}`: one owner's public artifacts.
pub fn owner(owner: &str, artifacts: &[ArtifactSummary]) -> Markup {
    layout(
        &format!("{owner} — artifact"),
        html! {
            h1 { a href="/" { "artifact" } " / " (owner) }
            @if artifacts.is_empty() {
                p { "Nothing public under this name." }
            }
            (artifact_list(artifacts))
        },
    )
}

/// `/a/{owner}/{name}/` when the artifact brought no `index.html` of its own.
///
/// The file list rather than a redirect to one: an artifact that is a pile of
/// SVGs and MP3s with no entry file is served as exactly what it is.
pub fn files(owner: &str, name: &str, files: &[String]) -> Markup {
    layout(
        &format!("{owner}/{name} — artifact"),
        html! {
            h1 { a href="/" { "artifact" } " / " a href=(format!("/a/{owner}")) { (owner) } " / " (name) }
            p { "This artifact has no index.html; its files:" }
            ul {
                @for file in files {
                    li { a href=(file) { (file) } }
                }
            }
        },
    )
}
