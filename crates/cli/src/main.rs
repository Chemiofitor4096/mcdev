mod args;
mod commands;
mod mcp;

use args::{Action, Cli, Service};
use clap::Parser;
use mcdev_core::ipc;
use serde_json::json;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = if matches!(cli.command, Action::Worker) {
        mcdev_core::supervisor::run_worker().map(|_| 0)
    } else {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
            .block_on(async {
                if matches!(
                    cli.command,
                    Action::Service {
                        action: Service::Run
                    }
                ) {
                    ipc::serve(ipc::home()?).await?;
                    return Ok(0);
                }
                commands::execute(&cli).await
            })
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            if cli.json {
                println!("{}", json!({"error":format!("{e:#}"),"ok":false}))
            } else {
                eprintln!("MCDev · {e:#}")
            }
            ExitCode::from(1)
        }
    }
}
