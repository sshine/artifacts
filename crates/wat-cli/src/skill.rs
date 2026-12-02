//! The markdown the `instructions` subcommand prints.
//!
//! `include_str!` of the file the repo keeps, so the skill an agent installs and
//! the binary that serves it are the same text by construction.

pub const SKILL_MD: &str = include_str!("../../../skill/create-wat-artifact/SKILL.md");
