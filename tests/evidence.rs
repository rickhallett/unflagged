use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use unflagged::{compare_help, demo};
use wait_timeout::ChildExt;

const FROM: &str = "0.178.0";
const TO: &str = "0.179.0";

#[test]
fn offline_demo_links_each_addition_to_a_parser_check() -> Result<()> {
    let evidence = demo()?;
    assert_eq!(evidence["tool"], "codex");
    assert_eq!(evidence["from"], FROM);
    assert_eq!(evidence["to"], TO);
    assert_eq!(evidence["top_level_help_identical"], true);
    let changes = evidence["changes"].as_array().unwrap();
    let probes = evidence["probes"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(changes.len(), probes.len());
    for (change, probe) in changes.iter().zip(probes) {
        assert_eq!(change["kind"], "added");
        assert_eq!(
            change["command"],
            format!("codex {}", probe["args"][0].as_str().unwrap())
        );
        assert_eq!(change["flag"], probe["args"][1]);
        assert_eq!(probe["from"], "rejected");
        assert_eq!(probe["to"], "accepted");
    }
    assert_eq!(evidence["negative_control"]["from"], "rejected");
    assert_eq!(evidence["negative_control"]["to"], "rejected");
    Ok(())
}

struct Capture {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Capture {
    fn classify(&self, flag: &str, help: &str) -> Result<&'static str> {
        let rejection = format!("error: unexpected argument '{flag}' found");
        match self.code {
            Some(0) if !help.is_empty() && self.stdout == help => Ok("accepted"),
            Some(2) if self.stderr.lines().next() == Some(&rejection) => Ok("rejected"),
            _ => bail!(
                "inconclusive parser check for {flag} (exit {:?})",
                self.code
            ),
        }
    }
}

#[test]
fn unexpected_output_or_unrelated_failure_is_inconclusive() {
    for code in [None, Some(0), Some(1), Some(2)] {
        let capture = Capture {
            code,
            stdout: String::new(),
            stderr: "error: unexpected argument '--other' found".into(),
        };
        assert!(capture.classify("--flag", "help text").is_err());
    }
}

fn run(version: &str, args: &[&str]) -> Result<Capture> {
    let binary = PathBuf::from(std::env::var_os("HOME").unwrap())
        .join(".local/share/mise/installs/codex")
        .join(version)
        .join("bin/codex");
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("stdout");
    let err = dir.path().join("stderr");
    let mut child = Command::new(binary)
        .args(args)
        .current_dir(dir.path())
        .env("CODEX_HOME", dir.path())
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out)?)
        .stderr(std::fs::File::create(&err)?)
        .spawn()?;
    let Some(status) = child.wait_timeout(Duration::from_secs(5))? else {
        child.kill()?;
        child.wait()?;
        bail!("codex {version} {args:?} timed out");
    };
    Ok(Capture {
        code: status.code(),
        stdout: std::fs::read_to_string(out)?,
        stderr: std::fs::read_to_string(err)?,
    })
}

fn checked(version: &str, args: &[&str]) -> Result<String> {
    let capture = run(version, args)?;
    ensure!(capture.code == Some(0), "codex {version} {args:?} failed");
    if args.last() == Some(&"--help") {
        ensure!(
            capture.stdout.contains("Usage: codex"),
            "missing usage for {version} {args:?}"
        );
    }
    Ok(capture.stdout)
}

fn probe(args: &[&str], before: &str, after: &str) -> Result<Value> {
    let from = run(FROM, args)?.classify(args[1], before)?;
    let to = run(TO, args)?.classify(args[1], after)?;
    Ok(json!({"args": args, "from": from, "to": to}))
}

#[test]
#[ignore = "requires both pinned Codex executables in the local mise installation"]
fn verify_capture() -> Result<()> {
    for version in [FROM, TO] {
        assert_eq!(
            checked(version, &["--version"])?.trim(),
            format!("codex-cli {version}")
        );
    }
    let top_level_help_identical = checked(FROM, &["--help"])? == checked(TO, &["--help"])?;
    let exec = ["exec", "--help"];
    let server = ["app-server", "--help"];
    let old = checked(FROM, &exec)?;
    let new = checked(TO, &exec)?;
    let old_server = checked(FROM, &server)?;
    let new_server = checked(TO, &server)?;
    let mut changes = compare_help("codex exec", &old, &new)?;
    changes.extend(compare_help("codex app-server", &old_server, &new_server)?);
    let probes = [
        probe(&["exec", "--no-subagents", "--help"], &old, &new)?,
        probe(&["exec", "--subagents", "--help"], &old, &new)?,
        probe(
            &["app-server", "--log-dir", ".", "--help"],
            &old_server,
            &new_server,
        )?,
    ];
    let control = probe(&["exec", "--unflagged-false-control", "--help"], &old, &new)?;
    let observed = json!({
        "tool": "codex", "from": FROM, "to": TO,
        "changes": changes, "top_level_help_identical": top_level_help_identical,
        "probes": probes, "negative_control": control
    });
    println!("{observed}");
    assert_eq!(observed, demo()?);
    Ok(())
}
