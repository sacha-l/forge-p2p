//! CLI entrypoint for local P2P llama.cpp RPC coordination.

use anyhow::Result;
use clap::Parser;

use local_p2p_inference::cli::{wait_helpers_explicit, Cli, JoinCmd, ModelsCmd, Role};
use local_p2p_inference::helper::{self};
use local_p2p_inference::join::{fill_helper_defaults, fill_main_defaults};
use local_p2p_inference::main_role::{self};
use local_p2p_inference::models::{fetch_model, list_models};
use local_p2p_inference::notes;
use local_p2p_inference::preflight::{print_report, run_preflight, PreflightOpts};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "local_p2p_inference=info,forge_ui=info".into()),
        )
        .init();

    let argv: Vec<String> = std::env::args().collect();
    let wait_explicit = wait_helpers_explicit(&argv);

    match Cli::parse().role {
        Role::Preflight {
            llama_bin_dir,
            model,
            ports,
        } => {
            let report = run_preflight(&PreflightOpts {
                llama_bin_dir,
                model,
                ports,
            })?;
            print_report(&report);
            Ok(())
        }
        Role::Models { cmd } => match cmd {
            ModelsCmd::List => list_models(),
            ModelsCmd::Fetch { id } => {
                fetch_model(&id).await?;
                Ok(())
            }
        },
        Role::Join { cmd } => match cmd {
            JoinCmd::Helper { flags } => {
                let mut opts = flags.into_opts();
                fill_helper_defaults(&mut opts, true);
                helper::run(opts).await
            }
            JoinCmd::Main { flags } => {
                let mut opts = flags.into_opts(wait_explicit);
                fill_main_defaults(&mut opts)?;
                main_role::run(opts).await
            }
        },
        Role::Helper { flags } => {
            let mut opts = flags.into_opts();
            fill_helper_defaults(&mut opts, false);
            helper::run(opts).await
        }
        Role::Main { flags } => {
            let mut opts = flags.into_opts(wait_explicit);
            fill_main_defaults(&mut opts)?;
            main_role::run(opts).await
        }
        Role::Notes { cmd } => notes::run_cli(cmd).await,
    }
}
