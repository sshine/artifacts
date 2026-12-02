//! What `artifact` accepts on the command line.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use clap_complete::Shell;

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Push, list and take back artifacts on artifact.shine.town"
)]
pub struct Cli {
    /// The artifact server the commands talk to.
    #[arg(
        long,
        global = true,
        env = "ARTIFACT_SERVER",
        default_value = "https://artifact.shine.town"
    )]
    pub server: String,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Log in through the identity provider, and store the token.
    Login(LoginArgs),

    /// Push a file or a directory as an artifact.
    Push(PushArgs),

    /// List the artifacts this identity has pushed.
    List,

    /// Make an artifact visible only to its owner.
    Private { name: String },

    /// Make an artifact visible to anyone with the URL.
    Public { name: String },

    /// Take an artifact back: gone for everyone, kept so a re-push revives it.
    Retract { name: String },

    /// Who the stored token says you are, as the server sees it.
    Whoami,

    /// Print shell completion for the given shell.
    Completion { shell: Shell },

    /// Print the agent skill that publishes artifacts.
    ///
    /// Served here for the same reason completion is: so that what an agent
    /// loads and what the binary does cannot drift apart.
    Instructions,
}

#[derive(Debug, clap::Args)]
pub struct LoginArgs {
    /// The identity provider's issuer identifier.
    #[arg(
        long,
        env = "ARTIFACT_OIDC_ISSUER",
        default_value = "https://zitadel.shine.town"
    )]
    pub issuer: String,

    /// The `artifact` client's ID at the provider. What the device page asks you to
    /// log in *as*.
    #[arg(long, env = "ARTIFACT_CLIENT_ID")]
    pub client_id: String,
}

#[derive(Debug, clap::Args)]
pub struct PushArgs {
    /// A single HTML file, or the artifact's directory.
    pub path: PathBuf,

    /// The artifact's name; defaults to a slug of the path's own name.
    #[arg(long)]
    pub name: Option<String>,

    /// Override the files of an artifact that already exists under the name.
    #[arg(long)]
    pub force: bool,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use clap::CommandFactory as _;

    fn parse(argv: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("artifact").chain(argv.iter().copied()))
    }

    #[test]
    fn the_command_line_is_internally_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn a_push_defaults_its_name_and_may_force() {
        let cli = parse(&["push", "dir/", "--force"]).expect("parses");
        let Command::Push(push) = cli.command else {
            panic!("not a push");
        };
        assert!(push.name.is_none());
        assert!(push.force);
    }

    #[test]
    fn login_needs_a_client_id() {
        let err = parse(&["login"]).expect_err("client id is required");
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }
}
