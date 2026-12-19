use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use serde_json::Value;
use tempfile::TempDir;
use wait_timeout::ChildExt;

use crate::prompt::brief;
use crate::schema::{output_schema, validate_review};

/// Default upper bound for a single model review invocation.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(90);

/// Maximum allowed size of serialized evidence passed to `review`.
pub const MAX_EVIDENCE_BYTES: usize = 1_048_576;

/// Maximum allowed size of operator context passed to `review`.
pub const MAX_CONTEXT_BYTES: usize = 16_384;

/// Maximum bytes read back from the model output file before rejecting.
const MAX_OUTPUT_BYTES: u64 = 64 * 1024;

/// Configuration for running the Codex CLI review subprocess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewerConfig {
    binary: PathBuf,
    timeout: Duration,
}

impl Default for ReviewerConfig {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("codex"),
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

impl ReviewerConfig {
    /// Creates the default configuration (`codex` on `PATH`, 90s timeout).
    pub fn new() -> Self {
        Self::default()
    }

    /// Overrides the Codex executable path.
    pub fn with_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Overrides the subprocess timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the configured executable path.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Returns the configured timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// Runs a review with explicit configuration (primarily for testing or custom timeouts/paths).
pub fn review_with_config(
    evidence: &Value,
    context: &str,
    config: &ReviewerConfig,
) -> Result<Value> {
    validate_inputs(evidence, context, config)?;

    let prompt = brief(evidence, context);

    // Keep the agent's working root completely empty and separate from I/O files.
    let work_dir = TempDir::new()
        .map_err(|_| anyhow::anyhow!("failed to create empty review working directory"))?;
    let io_dir = TempDir::new()
        .map_err(|_| anyhow::anyhow!("failed to create temporary review I/O directory"))?;

    let schema_path = io_dir.path().join("output-schema.json");
    let output_path = io_dir.path().join("last-message.json");

    let schema_bytes = serde_json::to_vec(&output_schema())
        .map_err(|_| anyhow::anyhow!("failed to serialize review output schema"))?;
    fs::write(&schema_path, schema_bytes)
        .map_err(|_| anyhow::anyhow!("failed to write review output schema"))?;

    let mut command = Command::new(&config.binary);
    command
        .arg("exec")
        .arg("--ephemeral")
        .arg("--sandbox")
        .arg("read-only")
        .arg("--ignore-user-config")
        .arg("--ignore-rules")
        .arg("--no-subagents")
        .arg("--skip-git-repo-check")
        .arg("--color")
        .arg("never")
        .arg("--cd")
        .arg(work_dir.path())
        .arg("--output-schema")
        .arg(&schema_path)
        .arg("--output-last-message")
        .arg(&output_path)
        .arg("-")
        .current_dir(work_dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = command
        .spawn()
        .map_err(|err| anyhow::anyhow!("failed to launch codex executable: {}", err.kind()))?;

    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        bail!("failed to open stdin pipe for codex review");
    };

    let prompt_bytes = prompt.into_bytes();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&prompt_bytes);
        let _ = stdin.flush();
    });

    let status = match child.wait_timeout(config.timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            bail!(
                "codex review timed out after {}ms",
                config.timeout.as_millis()
            );
        }
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            bail!("failed while waiting for codex review: {}", err.kind());
        }
    };

    let _ = writer.join();

    if !status.success() {
        match status.code() {
            Some(code) => bail!("codex review exited with status {code}"),
            None => bail!("codex review was terminated by a signal"),
        }
    }

    let raw_output = read_bounded_output(&output_path)?;
    validate_review(&raw_output)
}

fn validate_inputs(evidence: &Value, context: &str, config: &ReviewerConfig) -> Result<()> {
    if config.binary.as_os_str().is_empty() {
        bail!("reviewer executable path must not be empty");
    }

    if config.timeout.is_zero() {
        bail!("reviewer timeout must be greater than zero");
    }

    let Some(map) = evidence.as_object() else {
        bail!("evidence must be a non-empty JSON object");
    };

    if map.is_empty() {
        bail!("evidence must be a non-empty JSON object");
    }

    let evidence_bytes = serde_json::to_vec(evidence)
        .map_err(|_| anyhow::anyhow!("evidence could not be serialized as JSON"))?;
    if evidence_bytes.len() > MAX_EVIDENCE_BYTES {
        bail!("evidence exceeds maximum allowed size of {MAX_EVIDENCE_BYTES} bytes");
    }

    if context.contains('\0') {
        bail!("context must not contain NUL bytes");
    }

    if context.len() > MAX_CONTEXT_BYTES {
        bail!("context exceeds maximum allowed size of {MAX_CONTEXT_BYTES} bytes");
    }

    Ok(())
}

fn read_bounded_output(path: &Path) -> Result<String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            bail!("codex review exited successfully without writing an output file");
        }
        Err(err) => {
            bail!("failed to read review output file: {}", err.kind());
        }
    };

    let mut buffer = Vec::new();
    file.take(MAX_OUTPUT_BYTES + 1)
        .read_to_end(&mut buffer)
        .map_err(|err| anyhow::anyhow!("failed to read review output file: {}", err.kind()))?;

    if buffer.len() as u64 > MAX_OUTPUT_BYTES {
        bail!("review output exceeded maximum allowed size of {MAX_OUTPUT_BYTES} bytes");
    }

    String::from_utf8(buffer).map_err(|_| anyhow::anyhow!("review output was not valid UTF-8"))
}
