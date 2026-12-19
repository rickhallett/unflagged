use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    path::Path,
    process::ExitCode,
};
use tempfile::NamedTempFile;

const TOOLS: [&str; 3] = ["codex", "claude", "pi"];

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct State {
    unflagged_v1: BTreeMap<String, Value>,
}

impl State {
    fn read(path: &Path) -> Result<Self> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
            Ok(info) => ensure!(
                info.is_file() && info.len() < 65536,
                "expected a small, regular state file"
            ),
        }
        let state: Self = serde_json::from_slice(&fs::read(path)?)
            .context("refusing to overwrite an invalid state file")?;
        ensure!(
            state
                .unflagged_v1
                .keys()
                .all(|k| TOOLS.contains(&k.as_str())),
            "unrecognised tool in state"
        );
        Ok(state)
    }
    fn save(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut staging = NamedTempFile::new_in(parent).context("open state directory")?;
        serde_json::to_writer(&mut staging, self)?;
        staging.flush()?;
        staging.persist(path).context("commit state file")?;
        Ok(())
    }
}

pub fn check(tool: Option<&str>, path: Option<&Path>, json_output: bool) -> Result<ExitCode> {
    let mut state = path.map(State::read).transpose()?.unwrap_or_default();
    let mut records = vec![];
    let mut changed = vec![];
    for name in TOOLS.into_iter().filter(|n| tool.is_none_or(|t| t == *n)) {
        let row = unflagged::inventory::check(name);
        if state.unflagged_v1.get(name) != Some(&row) {
            changed.push(name);
            state.unflagged_v1.insert(name.to_owned(), row.clone());
        }
        records.push(row);
    }
    let mut out = std::io::stdout().lock();
    let incomplete = records.iter().all(|r| r["status"] == "missing")
        || records.iter().any(|r| r["status"] == "unknown");
    if json_output {
        writeln!(
            out,
            "{}",
            json!({"schema_version":1,"kind":"check","records":records,"changed":changed,"complete":!incomplete})
        )?;
    } else {
        for r in &records {
            let get = |k: &str| r[k].as_str().unwrap_or("—");
            if changed.contains(&get("tool")) {
                writeln!(
                    out,
                    "{:<8} {:<12} → {:<12} {}  {}",
                    get("tool"),
                    get("installed"),
                    get("latest"),
                    get("status"),
                    r["reason"].as_str().unwrap_or("")
                )?;
            }
        }
    }
    // Commit only after the complete report made it to the output stream.
    out.flush()?;
    if let Some(path) = path
        && !changed.is_empty()
    {
        state.save(path)?;
    }
    Ok(if incomplete {
        ExitCode::from(3)
    } else {
        ExitCode::SUCCESS
    })
}
