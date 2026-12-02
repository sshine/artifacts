//! The markdown the `instructions` subcommand prints.
//!
//! `include_str!` of the file the repo keeps beside the crate: crate2nix gives
//! each crate its own directory as source, so an asset that lived above the
//! crate would be outside the build sandbox — the same class of problem qr's
//! sqlx cache solves with an environment variable, solved here by not needing
//! to reach out.

pub const SKILL_MD: &str = include_str!("../skill/SKILL.md");
