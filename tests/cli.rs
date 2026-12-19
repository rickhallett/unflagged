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
