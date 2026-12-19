use anyhow::{Result, bail};
use serde_json::{Value, json};

pub const REQUIRED_FIELDS: [&str; 3] = ["opportunity", "compatibility", "verify"];
pub const MAX_FIELD_CHARS: usize = 1_200;

/// Returns the JSON Schema enforced on the model's structured review output.
pub fn output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["opportunity", "compatibility", "verify"],
        "properties": {
            "opportunity": {
                "type": "string",
                "description": "One direct plain English sentence (ideally 120-180 characters) naming the user or team benefit from a new capability in the evidence rather than restating the feature, or stating none is evidenced."
            },
            "compatibility": {
                "type": "string",
                "description": "One direct plain English sentence (ideally 120-180 characters) naming how observed changes could break existing jobs or automation, keeping facts distinct from claims and noting failed-probe blind spots."
            },
            "verify": {
                "type": "string",
                "description": "One direct plain English sentence (ideally 120-180 characters) naming the specific runtime unknowns, failed probes, or unproven upstream claims the team should test before upgrading."
            }
        }
    })
}

/// Parses and strictly validates raw JSON output from a review model.
///
/// Error messages intentionally omit raw input text and unknown field names
/// so untrusted output or echoed prompts cannot leak into logs.
pub fn validate_review(raw: &str) -> Result<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("review output was empty");
    }

    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|_| anyhow::anyhow!("review output was not valid JSON"))?;

    let Some(map) = parsed.as_object() else {
        bail!("review output must be a JSON object");
    };

    for field in REQUIRED_FIELDS {
        if !map.contains_key(field) {
            bail!("review output is missing required field '{field}'");
        }
    }

    if map.len() != REQUIRED_FIELDS.len() {
        bail!(
            "review output contained unexpected fields (expected exactly {})",
            REQUIRED_FIELDS.len()
        );
    }

    let mut validated = serde_json::Map::with_capacity(REQUIRED_FIELDS.len());
    for field in REQUIRED_FIELDS {
        let Some(raw_value) = map.get(field).and_then(Value::as_str) else {
            bail!("review field '{field}' must be a string");
        };

        let normalized = normalize_field(field, raw_value)?;
        validated.insert(field.to_string(), Value::String(normalized));
    }

    Ok(Value::Object(validated))
}

fn normalize_field(field: &str, value: &str) -> Result<String> {
    if value.contains('\0') {
        bail!("review field '{field}' contained a NUL byte");
    }

    if value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        bail!("review field '{field}' contained disallowed control characters");
    }

    let normalized = value.replace("\r\n", "\n").trim().to_string();
    if normalized.is_empty() {
        bail!("review field '{field}' must be non-empty");
    }

    if normalized.chars().count() > MAX_FIELD_CHARS {
        bail!("review field '{field}' exceeded maximum length of {MAX_FIELD_CHARS} characters");
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_review_and_trims_whitespace() {
        let raw = r#"
        {
            "opportunity": "  New --output-schema flag removes brittle regex parsing.  ",
            "compatibility": "Observed: --legacy-mode removed.\r\nVerify scripts before upgrade.",
            "verify": "Upstream release notes claim lower latency; probe did not measure runtime."
        }
        "#;

        let val = validate_review(raw).expect("valid review");
        assert_eq!(
            val["opportunity"],
            "New --output-schema flag removes brittle regex parsing."
        );
        assert_eq!(
            val["compatibility"],
            "Observed: --legacy-mode removed.\nVerify scripts before upgrade."
        );
        assert_eq!(
            val["verify"],
            "Upstream release notes claim lower latency; probe did not measure runtime."
        );
    }

    #[test]
    fn rejects_empty_and_malformed_outputs_without_leaking_payload() {
        let secret = "SUPER_SECRET_PAYLOAD_12345";

        let err = validate_review("   \n\t  ").unwrap_err();
        assert!(err.to_string().contains("empty"));

        let err = validate_review(&format!("not json {secret}")).unwrap_err();
        assert!(!err.to_string().contains(secret));

        let err = validate_review(&format!(
            r#"{{"opportunity":"a","compatibility":"b","verify":"c","{secret}":"x"}}"#
        ))
        .unwrap_err();
        assert!(!err.to_string().contains(secret));

        let err = validate_review(r#"{"opportunity":"a","compatibility":"   ","verify":"c"}"#)
            .unwrap_err();
        assert!(err.to_string().contains("compatibility"));
        assert!(err.to_string().contains("non-empty"));

        let err =
            validate_review(r#"{"opportunity":123,"compatibility":"b","verify":"c"}"#).unwrap_err();
        assert!(err.to_string().contains("must be a string"));

        let long_text = "a".repeat(MAX_FIELD_CHARS + 1);
        let err = validate_review(&format!(
            r#"{{"opportunity":"{long_text}","compatibility":"b","verify":"c"}}"#
        ))
        .unwrap_err();
        assert!(err.to_string().contains("exceeded maximum length"));
        assert!(!err.to_string().contains(&long_text));
    }

    #[test]
    fn schema_has_expected_strict_structure() {
        let schema = output_schema();
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        let required = schema["required"].as_array().expect("required array");
        assert_eq!(required.len(), 3);
        for field in REQUIRED_FIELDS {
            assert!(required.iter().any(|v| v == field));
            assert_eq!(schema["properties"][field]["type"], "string");
        }
    }
}
