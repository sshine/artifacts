//! The markdown the `instructions` subcommand prints.
//!
//! The skill is authored at `skills/create-artifact/` so agency-manager can
//! vendor it, and the crate carries a symlink to it for local cargo builds.
//! crate2nix gives each crate its own directory as source, so the sandbox
//! cannot follow that symlink out of the store; `nix/_cargo-nix.nix` copies
//! the real directory into the crate's source before the build.

pub const SKILL_MD: &str = include_str!("../skill/SKILL.md");
