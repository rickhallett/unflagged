//! Review only stable versions whose endpoints both appear in a bounded window.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeMap, process::Command};
use unflagged::inventory::version;

// A single release can include hundreds of build assets. Skip them during
// deserialization so they never reach the report or the review prompt.
#[derive(serde::Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    tag_name: String,
    html_url: Option<String>,
    body: Option<String>,
}

pub fn fetch(tool: &str, from: Option<&str>, to: Option<&str>) -> Result<Value> {
    let repo = match tool {
        "codex" => "openai/codex",
        "claude" => "anthropics/claude-code",
        "pi" => "earendil-works/pi",
        _ => bail!("unsupported release source"),
    };
    let row;
    let (from, to) = match (from, to) {
        (Some(start), Some(end)) => (start, end),
        (None, None) => {
            row = unflagged::inventory::check(tool);
            match row["status"].as_str() {
                Some("update") => (
                    row["installed"].as_str().unwrap(),
                    row["latest"].as_str().unwrap(),
                ),
                Some("current" | "ahead") => bail!(
                    "no pending {tool} update; specify --from and --to to review a past release"
                ),
                _ => bail!("could not identify a managed {tool} update; provide --from and --to"),
            }
        }
        _ => bail!("specify both --from and --to"),
    };
    let (Some(a), Some(b)) = (version(from), version(to)) else {
        bail!("use stable versions such as 0.178.0")
    };
    ensure!(a < b, "--from must be older than --to");
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let output = Command::new("curl")
        .args([
            "-q",
            "-fsS",
            "--compressed",
            "--connect-timeout",
            "5",
            "--max-time",
            "20",
            "--max-filesize",
            "25165824",
            &url,
        ])
        .output()
        .context("start curl to read GitHub releases")?;
    ensure!(
        output.status.code() != Some(63),
        "{repo} release metadata exceeded the 24 MiB transfer limit"
    );
    ensure!(
        output.status.success(),
        "could not fetch {repo} releases (curl exit {}); check connection or public GitHub API limits",
        output.status.code().unwrap_or(-1)
    );
    let releases: Vec<Release> =
        serde_json::from_slice(&output.stdout).context("expected a GitHub release list")?;
    let prefix = if tool == "codex" { "rust-v" } else { "v" };
    let notes = select(&releases, prefix, a, b)?;
    ensure!(
        serde_json::to_vec(&notes)?.len() <= 100_000,
        "large release range; split it at an intermediate version"
    );
    Ok(json!({"tool":tool,"from":from,"to":to,"source":url,"releases":notes}))
}

fn select(rows: &[Release], prefix: &str, from: [u64; 3], to: [u64; 3]) -> Result<Vec<Value>> {
    let mut found_start = false;
    let mut versions = BTreeMap::new();
    for row in rows {
        if row.draft || row.prerelease {
            continue;
        }
        let Some(tag) = row.tag_name.strip_prefix(prefix) else {
            continue;
        };
        let Some(key) = version(tag) else { continue };
        found_start |= key == from;
        if key <= from || key > to {
            continue;
        }
        let notes = row.body.as_deref().unwrap_or("").trim();
        ensure!(!notes.is_empty(), "release notes missing for {tag}");
        let link = row
            .html_url
            .as_deref()
            .filter(|v| v.starts_with("https://github.com/") && !v.chars().any(char::is_control))
            .context("release has no GitHub link")?;
        let entry = json!({"version":tag,"url":link,"notes":notes});
        ensure!(
            versions.insert(key, entry).is_none(),
            "duplicate release {tag}"
        );
    }
    ensure!(
        found_start && versions.contains_key(&to),
        "both versions must appear in the 30 most recent GitHub releases; try a recent range"
    );
    Ok(versions.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(tag: &str) -> Release {
        serde_json::from_value(json!({"draft":false,"prerelease":false,"tag_name":tag,"html_url":"https://github.com/example","body":"release notes","assets":[{"url":"unused"}]})).unwrap()
    }
    #[test]
    fn keeps_intermediate_changes_but_excludes_the_installed_version() {
        let mut preview = item("v1.0.5");
        preview.prerelease = true;
        let values = [
            item("v1.0.10"),
            item("v1.0.0"),
            item("v1.0.2"),
            preview,
            item("v1.0.4-beta"),
        ];
        let notes = select(&values, "v", [1, 0, 0], [1, 0, 10]).unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0]["version"], "1.0.2");
        assert_eq!(notes[1]["version"], "1.0.10");
    }
    #[test]
    fn incomplete_ranges_and_empty_notes_are_errors() {
        let mut rows = [item("rust-v1.0.0"), item("rust-v1.0.1")];
        assert!(select(&rows, "rust-v", [0, 9, 9], [1, 0, 1]).is_err());
        rows[1].body = Some(" ".into());
        assert!(select(&rows, "rust-v", [1, 0, 0], [1, 0, 1]).is_err());
    }
}
