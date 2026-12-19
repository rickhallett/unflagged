//! Read-only checks for the active CLI installations.

use serde_json::{Value, json};
use std::{
    env,
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

/// Probe only supported tools. Never expose probe output or local paths on failure.
pub fn check(tool: &str) -> Value {
    let mut result = json!({
        "tool": null, "installed": null, "latest": null, "manager": null,
        "status": "unknown", "reason": "unsupported tool"
    });
    if !matches!(tool, "codex" | "claude" | "pi") {
        return result;
    }
    result["tool"] = json!(tool);
    let Some(active) = executable(tool) else {
        result["status"] = json!("missing");
        result["reason"] = json!("executable not found");
        return result;
    };
    result["reason"] = json!("active version unavailable");
    let Some(output) = probe(&active, &["--version"]) else {
        return result;
    };
    let installed = match tool {
        "codex" => output.strip_prefix("codex-cli "),
        "claude" => output.strip_suffix(" (Claude Code)"),
        _ => None,
    }
    .unwrap_or(&output);
    let Some(local) = version(installed) else {
        return result;
    };
    result["installed"] = json!(installed);
    result["reason"] = json!("could not verify installation manager");
    let Some(mise) = executable("mise") else {
        return result;
    };
    let Some(selected) = probe(&mise, &["which", tool]) else {
        return result;
    };
    if !owned(&active, &mise, Path::new(&selected), tool, installed) {
        return result;
    }
    result["manager"] = json!("mise");
    result["reason"] = json!("latest stable version unavailable");
    let Some(latest) = probe(&mise, &["latest", tool]) else {
        return result;
    };
    let Some(remote) = version(&latest) else {
        return result;
    };
    result["latest"] = json!(latest);
    result["status"] = json!(status(local, remote));
    result["reason"] = Value::Null;
    result
}

fn executable(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            path.is_file()
        })
}

fn owned(active: &Path, mise: &Path, selected: &Path, tool: &str, installed: &str) -> bool {
    if !selected.is_absolute() || !selected.is_file() {
        return false;
    }
    let (Ok(real), Ok(target)) = (active.canonicalize(), selected.canonicalize()) else {
        return false;
    };
    let shim = active.ends_with(Path::new("shims").join(tool))
        && mise.canonicalize().is_ok_and(|path| path == real);
    matches_install(&real, &target, shim, tool, installed)
}

fn matches_install(real: &Path, target: &Path, shim: bool, tool: &str, installed: &str) -> bool {
    // A shim points at mise itself. Verify its resolved installation against
    // the version actually reported, even when PATH uses a "latest" symlink.
    (real == target || shim)
        && target
            .ancestors()
            .skip(1)
            .any(|dir| dir.ends_with(Path::new("installs").join(tool).join(installed)))
}

/// Parse a stable three-part version without accepting prefixes or prereleases.
pub fn version(value: &str) -> Option<[u64; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn status(local: [u64; 3], remote: [u64; 3]) -> &'static str {
    use std::cmp::Ordering::*;
    match local.cmp(&remote) {
        Less => "update",
        Equal => "current",
        Greater => "ahead",
    }
}

fn probe(program: &Path, args: &[&str]) -> Option<String> {
    run(Command::new(program).args(args), Duration::from_secs(10))
}

fn run(command: &mut Command, timeout: Duration) -> Option<String> {
    // A file keeps verbose probes from blocking on a full pipe and avoids
    // waiting for EOF from descendants that inherited stdout.
    let mut output = tempfile::tempfile().ok()?;
    let mut child = command
        .env("MISE_AUTO_INSTALL", "false")
        .env("MISE_NOT_FOUND_AUTO_INSTALL", "false")
        .stdin(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    match child.wait_timeout(timeout) {
        Ok(Some(status)) if status.success() => {}
        Ok(Some(_)) => return None,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    }
    output.rewind().ok()?;
    let mut text = String::new();
    output.take(4097).read_to_string(&mut text).ok()?;
    let line = text.trim();
    (text.len() <= 4096 && !line.is_empty() && !line.contains(['\r', '\n']))
        .then(|| line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_stable_versions_numerically() {
        let old = version("2.9.100").unwrap();
        let new = version("2.10.0").unwrap();
        assert_eq!(status(old, new), "update");
        assert_eq!(status(new, old), "ahead");
        assert_eq!(status(old, old), "current");
        for bad in [
            "",
            "1.2",
            "1.02.3",
            "1.2.3-beta",
            "1.2.3.4",
            "error 1.2.3",
            "1.2.+3",
        ] {
            assert_eq!(version(bad), None);
        }
    }

    #[test]
    fn rejects_wrappers_and_mismatched_versions() {
        let target = Path::new("/mise/installs/pi/1.2.3/pi/pi");
        let other = Path::new("/bin/pi");
        assert!(matches_install(target, target, false, "pi", "1.2.3"));
        assert!(matches_install(other, target, true, "pi", "1.2.3"));
        assert!(!matches_install(other, target, false, "pi", "1.2.3"));
        assert!(!matches_install(other, target, true, "pi", "1.2.4"));
        assert!(!matches_install(other, other, false, "pi", "1.2.3"));
    }

    #[test]
    fn unsupported_input_is_redacted() {
        let result = check("/private/tool");
        assert_eq!(result["status"], "unknown");
        assert!(result["tool"].is_null());
    }

    #[cfg(unix)]
    #[test]
    fn ignores_failed_ambiguous_and_timed_out_output() {
        for script in [
            "echo 1.2.3; exit 1",
            "echo 1.2.3; echo 1.2.4",
            "echo 1.2.3; exec sleep 5",
        ] {
            assert_eq!(
                run(
                    Command::new("/bin/sh").args(["-c", script]),
                    Duration::from_millis(100)
                ),
                None
            );
        }
    }

    #[test]
    #[ignore = "requires live installations and mise registry access"]
    fn live_inventory() {
        for tool in ["codex", "claude", "pi"] {
            let result = check(tool);
            println!("{result}");
            assert_eq!(result["manager"], "mise");
            assert!(result["reason"].is_null());
        }
    }
}
