mod watch;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::ExitCode, time::Instant};

#[derive(Parser)]
#[command(
    version,
    about = "Find changes to your coding agents before a shared job breaks."
)]
struct Cli {
    /// Print one versioned report for another program.
    #[arg(long, global = true)]
    json: bool,
    /// Show elapsed time on stderr, keeping stdout clean.
    #[arg(long, global = true)]
    trace: bool,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Check active versions against mise. Never install an update.
    Check {
        #[arg(value_parser=["codex","claude","pi"])]
        tool: Option<String>,
        /// Remember the last scan. Print only changes in text mode.
        #[arg(long)]
        state: Option<PathBuf>,
    },
    /// Compare long options in two saved help files.
    Diff {
        before: PathBuf,
        after: PathBuf,
        /// Name the command that produced both files.
        #[arg(long, default_value = "command")]
        command: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let start = Instant::now();
    let result = run(&cli);
    if cli.trace {
        eprintln!("unflagged · {} ms", start.elapsed().as_millis());
    }
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("unflagged: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode> {
    match &cli.action {
        Action::Check { tool, state } => watch::check(tool.as_deref(), state.as_deref(), cli.json),
        Action::Diff {
            before,
            after,
            command,
        } => {
            ensure!(
                !command.chars().any(char::is_control),
                "invalid command label"
            );
            let read = |p: &PathBuf| {
                fs::read_to_string(p).with_context(|| format!("read {}", p.display()))
            };
            let changes = unflagged::compare_help(command, &read(before)?, &read(after)?)?;
            let evidence = json!({"command":command,"changes":changes});
            if cli.json {
                println!(
                    "{}",
                    json!({"schema_version":1,"kind":"diff","evidence": evidence})
                );
            } else {
                show_changes(&evidence);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn show_changes(evidence: &Value) {
    if let Some(changes) = evidence["changes"].as_array() {
        if changes.is_empty() {
            println!("No long options added or removed.");
        }
        for change in changes {
            let marker = if change["kind"] == "added" { "+" } else { "-" };
            println!(
                "  {:<20} {marker} {}",
                change["command"].as_str().unwrap_or("?"),
                change["flag"].as_str().unwrap_or("?")
            );
        }
    }
}
