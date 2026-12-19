//! Read-only model review layer for Unflagged release-comparison evidence.
//!
//! Invokes an installed Codex CLI in ephemeral, read-only, no-user-config mode
//! via stdin with an explicit JSON Schema and validates that the response
//! contains concise, non-empty `opportunity`, `compatibility`, and `verify`
//! strings.

mod prompt;
mod runner;
mod schema;

use anyhow::Result;
use serde_json::Value;

pub use prompt::brief;
pub use runner::{
    DEFAULT_TIMEOUT, MAX_CONTEXT_BYTES, MAX_EVIDENCE_BYTES, ReviewerConfig, review_with_config,
};
pub use schema::{MAX_FIELD_CHARS, REQUIRED_FIELDS, output_schema, validate_review};

/// Reviews release-comparison `evidence` with optional operator `context` by
/// running the installed `codex` CLI in ephemeral, read-only, no-user-config
/// mode via stdin.
///
/// Returns a validated JSON object of the form:
/// `{"opportunity": "...", "compatibility": "...", "verify": "..."}`.
pub fn review(evidence: &Value, context: &str) -> Result<Value> {
    review_with_config(evidence, context, &ReviewerConfig::default())
}
