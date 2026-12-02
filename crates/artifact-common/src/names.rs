//! The names an artifact and its owner go by in URLs.
//!
//! Both become path segments under `/a/`, so both are lowercase slugs. Strict here
//! rather than in the server alone, because the CLI derives default names the same
//! way and its output should never be rejected by the thing it is about to send it
//! to.

/// A slug: `a-z0-9`, not starting with a digit-only-nothing, at most 64 characters.
///
/// A dash may not start or end the name, so two names differing only in where they
/// break words never produce the same directory with different spacing.
pub fn is_slug(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    if name.chars().count() > 64 {
        return false;
    }
    if name.ends_with('-') {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Turns an arbitrary label into a slug, or `None` when nothing survives.
///
/// The local part of an email-style login is what the server derives an owner name
/// from, which is why the `@` cuts rather than becoming a dash: `simon@shine.town`
/// is the name `simon`, not the name `simon-shine-town`.
pub fn slugify(label: &str) -> Option<String> {
    let local = label.split('@').next().unwrap_or(label);
    let mut out = String::new();
    let mut dash_pending = false;
    for c in local.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash_pending && !out.is_empty() {
                out.push('-');
            }
            dash_pending = false;
            out.push(c);
            if out.len() == 64 {
                break;
            }
        } else if c.is_ascii_uppercase() {
            // Case-folded rather than dropped, or `BlopPen` and `bloppen` would
            // quietly become two different names.
            if dash_pending && !out.is_empty() {
                out.push('-');
            }
            dash_pending = false;
            out.push(c.to_ascii_lowercase());
            if out.len() == 64 {
                break;
            }
        } else {
            dash_pending = true;
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn plain_slugs_are_accepted() {
        for name in ["a", "b0t", "hello-world", "x".repeat(64).as_str()] {
            assert!(is_slug(name), "{name}");
        }
    }

    #[test]
    fn anything_a_url_would_have_to_escape_is_refused() {
        for name in [
            "",
            "-leading",
            "trailing-",
            "Upper",
            "with space",
            "dot.txt",
            "a/b",
        ] {
            assert!(!is_slug(name), "{name}");
        }
    }

    #[test]
    fn slugify_folds_case_and_turns_punctuation_into_dashes() {
        assert_eq!(slugify("Blop Pen").as_deref(), Some("blop-pen"));
        assert_eq!(slugify("My Art.html").as_deref(), Some("my-art-html"));
        assert_eq!(slugify("--weird---name--").as_deref(), Some("weird-name"));
    }

    #[test]
    fn an_email_style_login_keeps_only_its_local_part() {
        assert_eq!(slugify("simon@shine.town").as_deref(), Some("simon"));
    }

    #[test]
    fn slugify_refuses_what_it_cannot_make_a_slug_of() {
        assert_eq!(slugify("---"), None);
        assert_eq!(slugify("@"), None);
        assert_eq!(slugify("✨"), None);
    }

    #[test]
    fn long_labels_are_truncated_not_refused() {
        let slug = slugify(&"a".repeat(100)).expect("truncated slug");
        assert_eq!(slug.len(), 64);
    }
}
