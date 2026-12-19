use serde_json::Value;
use std::{fs, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_unflagged"))
}

#[test]
fn check_does_not_repeat_or_confuse_missing_with_current() {
    let dir = tempfile::tempdir().unwrap();
    let probe = || {
        cli()
            .current_dir(dir.path())
            .env("PATH", dir.path())
            .args(["check", "codex", "--state", "scan.json"])
            .output()
            .unwrap()
    };
    let first = probe();
    assert_eq!(first.status.code(), Some(3));
    assert!(String::from_utf8(first.stdout).unwrap().contains("missing"));
    assert!(probe().stdout.is_empty());
    let p = dir.path().join("scan.json");
    fs::write(&p, "keep me").unwrap();
    assert!(!probe().status.success());
    assert_eq!(fs::read_to_string(p).unwrap(), "keep me");
}

#[test]
fn saved_captures_produce_structured_facts_and_trace_goes_to_stderr() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("old"), "--common\n--before\n").unwrap();
    fs::write(dir.path().join("new"), "--after\n--common\n").unwrap();
    let out = cli()
        .current_dir(dir.path())
        .args(["diff", "old", "new", "--trace", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!out.stderr.is_empty());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["evidence"]["changes"][0]["flag"], "--after");
    assert_eq!(v["evidence"]["changes"][1]["kind"], "removed");
}

#[test]
fn demo_evidence_and_prompt_need_no_model() {
    let temp = tempfile::tempdir().unwrap();
    for mode in ["--facts", "--brief"] {
        let result = cli()
            .env("PATH", temp.path())
            .args(["demo", mode, "--json"])
            .output()
            .unwrap();
        assert!(result.status.success());
        let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(doc["evidence"]["changes"].as_array().unwrap().len(), 3);
        assert!(doc.get("analysis").is_none());
        assert_eq!(doc.get("brief").is_some(), mode == "--brief");
    }
}

#[test]
fn failed_model_never_returns_a_canned_answer() {
    let temp = tempfile::tempdir().unwrap();
    let result = cli()
        .env("PATH", temp.path())
        .args(["demo", "--json"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(
        String::from_utf8(result.stderr)
            .unwrap()
            .contains("--brief")
    );
}

#[cfg(unix)]
#[test]
fn demo_calls_the_reviewer_with_the_supplied_workflow() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("codex");
    fs::write(&exe,r#"#!/bin/sh
set -eu
while [ "$1" != "--output-last-message" ]; do shift; done
input=$(/bin/cat)
case "$input" in
    *"overnight queue"*"--no-subagents"*) ;;
    *) exit 1 ;;
esac
echo '{"opportunity":"Reduce duplicate work","compatibility":"Hold the shared change","verify":"Check a real job"}' > "$2"
"#).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let out = cli()
        .env("PATH", dir.path())
        .args(["demo", "--json", "--context", "overnight queue"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["analysis"]["opportunity"], "Reduce duplicate work");
    assert_eq!(doc["evidence"]["top_level_help_identical"], true);
}

#[test]
fn inverted_or_partial_ranges_fail_before_network_access() {
    for args in [
        vec!["--from", "1.0.0"],
        vec!["--from", "1.0.0", "--to", "0.1.0"],
    ] {
        let out = cli()
            .args(["explain", "pi", "--facts"])
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn closed_reader_leaves_the_next_notification_pending() {
    let dir = tempfile::tempdir().unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = cli()
        .current_dir(dir.path())
        .env("PATH", dir.path())
        .args(["check", "codex", "--state", "scan.json"])
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(1));
    assert!(!dir.path().join("scan.json").exists());
}

#[test]
fn never_ignore_workflow_context() {
    let out = cli()
        .args(["diff", "before", "after", "--context", "jobs"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("--review or --brief")
    );
}

#[cfg(unix)]
#[test]
fn release_facts_include_notes_without_terminal_escapes() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("curl");
    fs::write(&exe,r#"#!/bin/sh
echo '[{"tag_name":"v1.0.0","draft":false,"prerelease":false},{"tag_name":"v1.0.1","draft":false,"prerelease":false,"body":"New output format\u001b[2J","html_url":"https://github.com/example"}]'
"#).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let out = cli()
        .env("PATH", dir.path())
        .args([
            "explain", "pi", "--from", "1.0.0", "--to", "1.0.1", "--facts",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("New output format"));
    assert!(!text.contains('\x1b'));
}

#[test]
fn readme_demo_keeps_the_measured_output_before_the_live_judgement() {
    let readme = include_str!("../README.md");
    let output = cli().args(["demo", "--facts"]).output().unwrap();
    assert!(output.status.success());
    let facts = String::from_utf8(output.stdout).unwrap();
    let example = readme.split_once("$ unflagged demo\n\n").unwrap().1;
    assert!(
        example.starts_with(&facts),
        "refresh the measured README example"
    );
    assert!(example[facts.len()..].starts_with("\nOPPORTUNITY"));
}
