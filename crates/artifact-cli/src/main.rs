//! The artifact CLI.

mod cli;
mod client;
mod config;
mod oidc;
mod push;
mod skill;

use std::{io::Write as _, process::ExitCode};

use artifact_common::{Visibility, is_slug, slugify};
use clap::{CommandFactory as _, Parser as _};
use cli::{Cli, Command};
use client::Wat;
use config::Credentials;

fn main() -> ExitCode {
    let cli = Cli::parse();

    // Every subcommand is async, but the device flow is the only one that could
    // outlive a coffee, and `login` printing between polls is still line-buffered
    // and immediate on a terminal.
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(source) => {
            eprintln!("error: no async runtime: {source}");
            return ExitCode::from(2);
        }
    };

    let code = match rt.block_on(run(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            report(&err);
            // Distinct from 1, so a script can tell a refused command from a
            // usage error clap already answered.
            ExitCode::from(2)
        }
    };
    let _ = std::io::stdout().flush();
    code
}

#[derive(Debug, thiserror::Error)]
enum RunError {
    #[error(transparent)]
    Oidc(#[from] oidc::OidcError),

    #[error(transparent)]
    Api(#[from] client::ApiError),

    #[error(transparent)]
    Config(#[from] config::ConfigError),

    #[error(transparent)]
    Collect(#[from] push::CollectError),

    #[error("there is no stored login; run `artifact login` first")]
    NoLogin,

    #[error("{name:?} is not a valid artifact name: lowercase letters, digits and dashes")]
    BadName { name: String },
}

fn report(err: &dyn std::error::Error) {
    eprintln!("error: {err}");
    let mut source = err.source();
    while let Some(cause) = source {
        eprintln!("  caused by: {cause}");
        source = cause.source();
    }
}

async fn run(cli: Cli) -> Result<(), RunError> {
    match cli.command {
        Command::Login(args) => login(&args.issuer, &args.client_id).await,
        Command::Push(args) => {
            let mut artifact = connect(&cli.server)?;
            let collected = push::collect(&args.path)?;

            let name = match args.name.as_deref() {
                Some(explicit) => explicit.to_owned(),
                None => collected.name.clone().ok_or_else(|| RunError::BadName {
                    name: args.path.to_string_lossy().into_owned(),
                })?,
            };
            if !is_slug(&name) {
                return Err(RunError::BadName { name });
            }

            let files: Vec<_> = collected
                .files
                .into_iter()
                .map(|(rel, source)| client::FilePart { rel, source })
                .collect();

            let accepted = artifact.push(&name, args.force, &files).await?;
            println!("{}", accepted.url);
            Ok(())
        }
        Command::List => {
            let mut artifact = connect(&cli.server)?;
            let list = artifact.list().await?;
            for artifact in &list.artifacts {
                let state = if artifact.retracted {
                    "retracted"
                } else {
                    artifact.visibility.as_str()
                };
                println!(
                    "{:<40} {:<10} {}",
                    artifact.name, state, artifact.updated_at
                );
            }
            Ok(())
        }
        Command::Private { name } => set_visibility(&cli.server, &name, Visibility::Private).await,
        Command::Public { name } => set_visibility(&cli.server, &name, Visibility::Public).await,
        Command::Retract { name } => {
            let mut artifact = connect(&cli.server)?;
            let artifact = artifact.retract(&name).await?;
            println!("retracted {} (push again to revive it)", artifact.name);
            Ok(())
        }
        Command::Whoami => {
            let mut artifact = connect(&cli.server)?;
            let who = artifact.whoami().await?;
            println!("{} ({})", who.name, who.sub);
            Ok(())
        }
        Command::Completion { shell } => {
            let mut stdout = std::io::stdout().lock();
            clap_complete::generate(shell, &mut Cli::command(), "artifact", &mut stdout);
            Ok(())
        }
        Command::Instructions => {
            print!("{}", skill::SKILL_MD);
            Ok(())
        }
    }
}

async fn set_visibility(server: &str, name: &str, visibility: Visibility) -> Result<(), RunError> {
    if !is_slug(name) {
        return Err(RunError::BadName {
            name: name.to_owned(),
        });
    }
    let mut artifact = connect(server)?;
    let artifact = artifact.set_visibility(name, visibility).await?;
    println!("{} is {}", artifact.name, artifact.visibility.as_str());
    Ok(())
}

fn connect(server: &str) -> Result<Wat, RunError> {
    let credentials = config::load()?.ok_or(RunError::NoLogin)?;
    Ok(Wat::new(server, credentials)?)
}

/// The device flow, end to end: one challenge printed, then patience.
async fn login(issuer: &str, client_id: &str) -> Result<(), RunError> {
    let http = reqwest::Client::new();
    let discovery = oidc::discover(issuer, &http).await?;

    let challenge =
        oidc::request_device(&http, &discovery.device_authorization_endpoint, client_id).await?;

    println!("Open this and enter the code:");
    println!("  {}", challenge.verification_uri);
    if let Some(complete) = &challenge.verification_uri_complete {
        println!("or just:");
        println!("  {}", complete);
    }
    println!("  code: {}", challenge.user_code);

    let deadline = tokio::time::Instant::now()
        + std::time::Duration::from_secs(challenge.expires_in.min(15 * 60));
    let mut wait = std::time::Duration::from_secs(challenge.interval.unwrap_or(5).max(1));

    let tokens = loop {
        if tokio::time::Instant::now() > deadline {
            return Err(oidc::OidcError::Expired.into());
        }
        tokio::time::sleep(wait).await;
        match oidc::poll_token(
            &http,
            &discovery.token_endpoint,
            client_id,
            &challenge.device_code,
        )
        .await?
        {
            oidc::DevicePoll::Granted(tokens) => break tokens,
            oidc::DevicePoll::Pending(seconds) => {
                wait = std::time::Duration::from_secs(seconds);
            }
        }
    };

    let user = oidc::userinfo(&http, &discovery.userinfo_endpoint, &tokens.access_token).await?;
    let name = user.label().and_then(slugify).unwrap_or_default();

    let credentials = Credentials {
        issuer: issuer.to_owned(),
        client_id: client_id.to_owned(),
        token_endpoint: discovery.token_endpoint.to_string(),
        userinfo_endpoint: discovery.userinfo_endpoint.to_string(),
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        sub: user.sub,
        name: name.clone(),
    };
    config::save(&credentials)?;

    println!("logged in as {name}");
    Ok(())
}
