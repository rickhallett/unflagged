mod releases;
mod report;
mod watch;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use serde_json::json;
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
    /// Ask Codex to assess a recorded change for a mixed-version team.
    Demo {
        #[command(flatten)]
        review: report::Options,
    },
    /// Check active versions against mise. Never install an update.
    Check {
        #[arg(value_parser=["codex","claude","pi"])]
        tool: Option<String>,
        /// Remember the last scan. Print only changes in text mode.
        #[arg(long)]
        state: Option<PathBuf>,
    },
    /// Review real GitHub releases using Codex. Defaults to the pending update.
    Explain {
        #[arg(value_parser=["codex","claude","pi"])]
        tool: String,
        #[arg(long, requires = "to")]
        from: Option<String>,
        #[arg(long, requires = "from")]
        to: Option<String>,
        #[command(flatten)]
        review: report::Options,
    },
    /// Compare long options in two saved help files.
    Diff {
        before: PathBuf,
        after: PathBuf,
        /// Name the command that produced both files.
        #[arg(long, default_value = "command")]
        command: String,
        /// Send the option changes and context to Codex.
        #[arg(long, conflicts_with_all=["brief","facts"])]
        review: bool,
        #[command(flatten)]
        opts: report::Options,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let start = Instant::now();
    let result = run(cli.action, cli.json, cli.trace);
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

fn run(action: Action, json: bool, trace: bool) -> Result<ExitCode> {
    match action {
        Action::Check { tool, state } => {
            return watch::check(tool.as_deref(), state.as_deref(), json);
        }
        Action::Demo { review } => report::render("demo", report::demo()?, &review, json, trace)?,
        Action::Explain {
            tool,
            from,
            to,
            review,
        } => {
            let evidence = releases::fetch(&tool, from.as_deref(), to.as_deref())?;
            report::render("explain", evidence, &review, json, trace)?;
        }
        Action::Diff {
            before,
            after,
            command,
            review,
            mut opts,
        } => {
            ensure!(
                !command.chars().any(char::is_control),
                "invalid command label"
            );
            ensure!(
                opts.context.is_none() || review || opts.brief,
                "diff --context requires --review or --brief"
            );
            let read = |p: &PathBuf| {
                fs::read_to_string(p).with_context(|| format!("read {}", p.display()))
            };
            let changes = unflagged::compare_help(&command, &read(&before)?, &read(&after)?)?;
            let evidence = json!({"command":command,"changes":changes});
            opts.facts = !review;
            report::render("diff", evidence, &opts, json, trace)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
