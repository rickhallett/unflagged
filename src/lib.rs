//! Compare long options advertised in command help.

pub mod inventory;

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use serde::Serialize;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub command: String,
    pub flag: String,
    pub kind: ChangeKind,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Removed,
}

/// Compare two successful plain-text help captures for the same command.
/// Recognises long options at the start of a row, optionally after a short alias.
/// Returns an error if either input contains no recognisable long options.
/// The caller must check process status before passing stdout here.
pub fn compare_help(command: &str, before: &str, after: &str) -> Result<Vec<Change>> {
    ensure!(!command.trim().is_empty(), "missing command name");
    let old = long_options(before).context("before help")?;
    let new = long_options(after).context("after help")?;
    Ok(old
        .symmetric_difference(&new)
        .map(|flag| Change {
            command: command.to_owned(),
            flag: (*flag).to_owned(),
            kind: if new.contains(flag) {
                ChangeKind::Added
            } else {
                ChangeKind::Removed
            },
        })
        .collect())
}

fn long_options(help: &str) -> Result<BTreeSet<&str>> {
    let flags: BTreeSet<_> = help.lines().filter_map(option_row).collect();
    ensure!(!flags.is_empty(), "no long options found");
    Ok(flags)
}

fn option_row(line: &str) -> Option<&str> {
    let mut row = line.trim_start();
    if let [b'-', alias, sep, ..] = row.as_bytes()
        && alias.is_ascii_alphanumeric()
        && matches!(sep, b',' | b' ' | b'\t')
    {
        row = row[3..].trim_start();
    }
    let name = row.split([' ', '\t', '=', ',', '[']).next()?;
    let suffix = name.strip_prefix("--")?;
    (suffix.starts_with(|c: char| c.is_ascii_alphanumeric())
        && suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
    .then_some(name)
}

/// Recorded help and parser evidence. Does not run Codex or read user files.
pub fn demo() -> Result<serde_json::Value> {
    Ok(serde_json::from_str(include_str!(
        "../tests/fixtures/codex.json"
    ))?)
}
