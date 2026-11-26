use std::process::ExitCode;

use clap::Parser;

use meraki_cli::api::MerakiClient;
use meraki_cli::auth::build_auth_store;
use meraki_cli::cli::handlers::{run_command, CliContext};
use meraki_cli::cli::output::CliStyle;
use meraki_cli::cli::{Command, MerakiCli};
use meraki_cli::config::AppConfig;
use meraki_cli::repl::run_standalone_repl;
use meraki_cli::tui::run_tui;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = MerakiCli::parse();
    let style = CliStyle::detect(cli.no_color);

    if let Err(err) = run(cli, style).await {
        eprintln!("{} {err}", style.bad("error:"));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run(mut cli: MerakiCli, style: CliStyle) -> meraki_cli::error::Result<()> {
    let config_path = cli
        .config
        .clone()
        .unwrap_or_else(AppConfig::default_config_path);
    let config = AppConfig::load(Some(&config_path))?;
    let backend = config.effective_auth_backend(cli.auth_store)?;
    let store = build_auth_store(backend, &config, Some(&config_path));

    let command = cli.command.take();
    // Config subcommands work even if the auth store (e.g. headless keyring) isn't reachable yet.
    let is_config_cmd = matches!(command, Some(Command::Config { .. }));
    let client = if is_config_cmd {
        MerakiClient::with_initial_session(&config, store, None)?
    } else {
        MerakiClient::new(&config, store)?
    };

    match command {
        None | Some(Command::Tui) => run_tui(client, config, config_path).await,
        Some(Command::Repl) => run_standalone_repl(client, config, config_path, style).await,
        Some(other) => {
            let mut ctx = CliContext {
                cli: &cli,
                config,
                config_path,
                client,
                style,
            };
            run_command(&mut ctx, other).await
        }
    }
}
