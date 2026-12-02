//! What the binary accepts, and what it refuses to start without.
//!
//! Every knob is a flag with an environment variable behind it. Secrets arrive by
//! file or by environment and never as a flag, because an argument is visible in
//! `kubectl describe pod` and in every process listing in the container.

use std::{net::SocketAddr, path::PathBuf};

use clap::{Args as ClapArgs, Parser, Subcommand};

use crate::StartupError;

#[derive(Debug, Parser)]
#[command(version, about = "artifact.shine.town, a bin for HTML artifacts")]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,

    /// Parse and validate everything, then exit without doing any of it.
    ///
    /// Global, so it can be appended to whatever the Helm chart renders. The chart and
    /// this binary are separate artifacts with no compiler between them, and this is
    /// what lets CI check that the flags one writes are the flags the other accepts.
    ///
    /// Deliberately no network: the checks are parse-level, so the check runs in a
    /// Nix sandbox with nothing to reach.
    #[arg(long, global = true)]
    pub check_config: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Serve the web service.
    Serve(ServeArgs),
}

#[derive(Debug, ClapArgs)]
pub struct ServeArgs {
    #[arg(long, env = "ARTIFACT_BIND", default_value = "0.0.0.0:8080")]
    pub bind: SocketAddr,

    /// Where the probes answer. A second port on purpose: /readyz touches the
    /// database and the volume, and is not something to route from the internet.
    #[arg(long, env = "ARTIFACT_HEALTH_BIND", default_value = "0.0.0.0:9090")]
    pub health_bind: SocketAddr,

    /// The public name, built into the URLs a push answers with.
    ///
    /// Never an in-cluster address: a URL handed to a chat or an agent outlives any
    /// Service.
    #[arg(
        long,
        env = "ARTIFACT_BASE_URL",
        default_value = "https://artifact.shine.town"
    )]
    pub base_url: String,

    /// Where artifact files and the database live. A mounted volume in a deployment.
    #[arg(long, env = "ARTIFACT_DATA_DIR", default_value = "/data")]
    pub data_dir: PathBuf,

    /// The OIDC provider's issuer identifier, e.g. https://zitadel.shine.town.
    ///
    /// Tokens whose `iss` is not this are refused before their signature is checked.
    #[arg(long, env = "ARTIFACT_OIDC_ISSUER")]
    pub oidc_issuer: String,

    /// The audience access tokens must carry: the `artifact` client's ID.
    ///
    /// Pushing is the thing this guards; every identity the provider issues a token
    /// to is allowed to push, and the gate is whether the token is for this client.
    #[arg(long, env = "ARTIFACT_OIDC_AUDIENCE")]
    pub oidc_audience: String,

    /// The multipart body limit. One request carries a whole artifact, so this is a
    /// whole-directory ceiling rather than a per-file one.
    #[arg(long, env = "ARTIFACT_MAX_BODY_BYTES", default_value_t = 536_870_912)]
    pub max_body_bytes: usize,
}

impl ServeArgs {
    /// The parse-level checks `--check-config` exists to run, without a network.
    pub fn validate(&self) -> Result<(), StartupError> {
        url::Url::parse(&self.base_url).map_err(|source| StartupError::BadUrl {
            what: "base URL",
            source,
        })?;
        url::Url::parse(&self.oidc_issuer).map_err(|source| StartupError::BadUrl {
            what: "OIDC issuer",
            source,
        })?;
        Ok(())
    }
}

/// Starts tracing on stderr.
///
/// `ARTIFACT_LOG` wins over `RUST_LOG`, so turning this service up does not also turn up
/// everything else sharing a shell.
pub fn init_tracing() {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::try_from_env("ARTIFACT_LOG")
        .or_else(|_| EnvFilter::try_from_default_env())
        .unwrap_or_else(|_| EnvFilter::new("artifact_server=info,tower_http=warn"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
}

/// Prints an error and everything underneath it.
///
/// By hand rather than through a reporting crate, so the chain is on stderr in the shape
/// a container log reads well in: one line, then one indented line per cause.
pub fn report(err: &dyn std::error::Error) {
    eprintln!("error: {err}");
    let mut source = err.source();
    while let Some(cause) = source {
        eprintln!("  caused by: {cause}");
        source = cause.source();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use clap::CommandFactory as _;

    fn parse(argv: &[&str]) -> Result<Args, clap::Error> {
        Args::try_parse_from(std::iter::once("artifact-server").chain(argv.iter().copied()))
    }

    #[test]
    fn the_command_line_is_internally_consistent() {
        Args::command().debug_assert();
    }

    #[test]
    fn check_config_is_accepted_after_every_subcommand() {
        // What the chart check relies on: whatever the manifest renders, plus this.
        let args = parse(&[
            "serve",
            "--oidc-issuer=https://zitadel.shine.town",
            "--oidc-audience=artifact",
            "--check-config",
        ])
        .expect("parses");
        assert!(args.check_config);
    }

    #[test]
    fn the_arguments_the_chart_renders_all_parse() {
        let args = parse(&[
            "serve",
            "--bind=0.0.0.0:8080",
            "--health-bind=0.0.0.0:9090",
            "--base-url=https://artifact.shine.town",
            "--data-dir=/data",
            "--oidc-issuer=https://zitadel.shine.town",
            "--oidc-audience=1234567890",
            "--max-body-bytes=536870912",
        ])
        .expect("the chart's arguments should parse");
        let Command::Serve(serve) = args.command;
        serve.validate().expect("the chart's values validate");
        assert!(!args.check_config);
    }

    #[test]
    fn a_base_url_that_is_not_one_is_refused_by_check_config() {
        let args = parse(&[
            "serve",
            "--oidc-issuer=https://zitadel.shine.town",
            "--oidc-audience=x",
            "--base-url=not a url",
        ])
        .expect("parses");
        let Command::Serve(serve) = args.command;
        serve
            .validate()
            .expect_err("a bad base URL should be caught before startup");
    }
}
