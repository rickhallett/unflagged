use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::time::Instant;

pub fn demo() -> Result<Value> {
    let mut evidence = unflagged::demo()?;
    evidence["vendor"] = json!({
        "url":"https://github.com/openai/codex/releases/tag/rust-v0.179.0",
        "claim":"Retrying a sandboxed command outside the sandbox now requires separate approval."
    });
    evidence["help_context"] = json!([
        "The new exec options express a per-thread preference about subagent tools. Feature settings can take precedence.",
        "app-server --log-dir sets the directory for SQLite logs.",
        "Probes checked argument parsing only. No jobs were executed."
    ]);
    Ok(evidence)
}

#[derive(clap::Args, Default)]
pub struct Options {
    /// Print evidence without sending it to a model.
    #[arg(long, conflicts_with_all = ["brief","context"])]
    pub facts: bool,
    /// Print the review prompt for your own agent instead of running Codex.
    #[arg(long)]
    pub brief: bool,
    /// Describe the workflow to assess. Do not include secrets.
    #[arg(long)]
    pub context: Option<String>,
}

pub fn render(
    kind: &str,
    evidence: Value,
    opts: &Options,
    json_mode: bool,
    trace: bool,
) -> Result<()> {
    let default = if kind == "demo" {
        "One shared script runs unattended code reviews on a mix of old and new machines. We want to bound delegation on quick checks without maintaining a separate global config per runner. What can we simplify? What would break if we changed the shared command today? Prioritise subagent flags and give one concrete rollout check."
    } else {
        "We run automated coding jobs across machines with different versions. Focus on changes that affect reliability, cost or manual work."
    };
    let context = opts.context.as_deref().unwrap_or(default);
    let mut doc = json!({"schema_version":1,"kind":kind,"evidence":evidence});
    if opts.brief {
        let prompt = unflagged_review::brief(&doc["evidence"], context);
        if json_mode {
            doc["brief"] = json!(prompt);
            writeln!(io::stdout(), "{doc}")?;
        } else {
            write!(io::stdout(), "{prompt}")?;
        }
        return Ok(());
    }
    if !json_mode {
        facts(kind, &doc["evidence"], opts.facts)?;
        io::stdout().flush()?;
    }
    if !opts.facts {
        let start = Instant::now();
        if !json_mode || trace {
            eprintln!("Reviewing with Codex…");
        }
        let review = unflagged_review::review(&doc["evidence"], context).context(
            "live review failed. Check Codex sign-in, or run with --brief for your own agent",
        )?;
        if trace {
            eprintln!("review · {} ms", start.elapsed().as_millis());
        }
        if !json_mode {
            for (key, title) in [
                ("opportunity", "OPPORTUNITY"),
                ("compatibility", "COMPATIBILITY"),
                ("verify", "VERIFY"),
            ] {
                writeln!(
                    io::stdout(),
                    "\n{title}\n{}",
                    review[key]
                        .as_str()
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                )?;
            }
        }
        doc["analysis"] = review;
    }
    if json_mode {
        writeln!(io::stdout(), "{doc}")?;
    }
    Ok(())
}

fn facts(kind: &str, evidence: &Value, include_notes: bool) -> Result<()> {
    if kind != "diff" {
        let label = match evidence["tool"].as_str() {
            Some("codex") => "Codex",
            Some("claude") => "Claude Code",
            _ => "Pi",
        };
        writeln!(
            io::stdout(),
            "{label} {} → {}\n",
            evidence["from"].as_str().unwrap(),
            evidence["to"].as_str().unwrap()
        )?;
    }
    if kind == "demo" {
        writeln!(io::stdout(), "  {:<20} unchanged", "codex --help")?;
    }
    if let Some(changes) = evidence["changes"].as_array() {
        if changes.is_empty() {
            writeln!(io::stdout(), "No long options added or removed.")?;
        }
        for change in changes {
            let marker = if change["kind"] == "added" { "+" } else { "-" };
            writeln!(
                io::stdout(),
                "  {:<20} {marker} {}",
                change["command"].as_str().unwrap_or("?"),
                change["flag"].as_str().unwrap_or("?")
            )?;
        }
    }
    if kind == "demo" {
        writeln!(
            io::stdout(),
            "\n  Parser checks        rejected before · accepted after"
        )?;
        writeln!(
            io::stdout(),
            "  Release notes        separate approval for unsandboxed retries"
        )?;
    }
    if let Some(releases) = evidence["releases"].as_array() {
        for release in releases {
            writeln!(
                io::stdout(),
                "  {}  {}",
                release["version"].as_str().unwrap(),
                release["url"].as_str().unwrap()
            )?;
            if include_notes {
                let clean: String = release["notes"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(|&c| !c.is_control() || matches!(c, '\n' | '\t'))
                    .collect();
                writeln!(io::stdout(), "\n{clean}\n")?;
            }
        }
    }
    Ok(())
}
