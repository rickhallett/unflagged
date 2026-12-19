#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use unflagged_review::{
    DEFAULT_TIMEOUT, MAX_CONTEXT_BYTES, MAX_EVIDENCE_BYTES, MAX_FIELD_CHARS, ReviewerConfig, brief,
    output_schema, review, review_with_config,
};

fn write_fake_codex(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    let script = format!("#!/bin/sh\nset -eu\n{body}\n");
    fs::write(&path, script).expect("write fake executable");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod fake executable");
    path
}

fn sample_evidence() -> Value {
    json!({
        "tool": "codex",
        "from_version": "0.178.0",
        "to_version": "0.179.0",
        "observed_diff": {
            "added_flags": ["exec --ignore-rules", "exec --no-subagents"],
            "removed_flags": [],
            "reordered_help": ["exec --color"]
        },
        "failed_probes": ["exec --cloud --help"],
        "upstream_claims": ["Faster startup when --ignore-user-config is set"]
    })
}

#[test]
fn valid_review_verifies_flags_empty_workdir_schema_and_stdin() {
    let temp = TempDir::new().expect("tempdir");
    let capture_dir = temp.path().join("capture");
    fs::create_dir(&capture_dir).expect("capture dir");

    let args_file = capture_dir.join("args.txt");
    let stdin_file = capture_dir.join("stdin.txt");
    let schema_copy = capture_dir.join("schema.json");
    let cwd_count_file = capture_dir.join("cwd-count.txt");
    let cd_count_file = capture_dir.join("cd-count.txt");
    let paths_distinct_file = capture_dir.join("paths-distinct.txt");

    let script = format!(
        r#"
args_file='{args}'
stdin_file='{stdin}'
schema_copy='{schema_copy}'
cwd_count_file='{cwd_count}'
cd_count_file='{cd_count}'
paths_distinct_file='{paths_distinct}'

: > "$args_file"
for arg in "$@"; do
    printf '%s\n' "$arg" >> "$args_file"
done

cd_dir=""
schema_path=""
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --cd)
            cd_dir="$2"
            shift 2
            ;;
        --output-schema)
            schema_path="$2"
            shift 2
            ;;
        --output-last-message)
            output_path="$2"
            shift 2
            ;;
        *)
            shift
            ;;
    esac
done

ls -A | wc -l | tr -d ' ' > "$cwd_count_file"
ls -A "$cd_dir" | wc -l | tr -d ' ' > "$cd_count_file"
schema_dir="$(dirname "$schema_path")"
if [ "$cd_dir" != "$schema_dir" ]; then
    printf 'distinct' > "$paths_distinct_file"
else
    printf 'same' > "$paths_distinct_file"
fi

cp "$schema_path" "$schema_copy"
cat > "$stdin_file"

echo "noisy stdout should be ignored"
echo "noisy stderr should be ignored" >&2

cat > "$output_path" <<'EOF'
{{
  "opportunity": "  Observed: exec --ignore-rules and --no-subagents let CI drop custom wrapper scripts.  ",
  "compatibility": "No breaking flag removals observed; pure help reordering on --color is non-breaking, though exec --cloud could not be probed.",
  "verify": "Verify exec --cloud behavior directly because its probe failed, and benchmark the upstream startup latency claim."
}}
EOF
"#,
        args = args_file.display(),
        stdin = stdin_file.display(),
        schema_copy = schema_copy.display(),
        cwd_count = cwd_count_file.display(),
        cd_count = cd_count_file.display(),
        paths_distinct = paths_distinct_file.display(),
    );

    let bin = write_fake_codex(temp.path(), "fake-codex", &script);
    let evidence = sample_evidence();
    let context = "Headless CI jobs running read-only codex exec checks";
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let result = review_with_config(&evidence, context, &config).expect("review succeeds");

    assert_eq!(
        result,
        json!({
            "opportunity": "Observed: exec --ignore-rules and --no-subagents let CI drop custom wrapper scripts.",
            "compatibility": "No breaking flag removals observed; pure help reordering on --color is non-breaking, though exec --cloud could not be probed.",
            "verify": "Verify exec --cloud behavior directly because its probe failed, and benchmark the upstream startup latency claim."
        })
    );

    let args: Vec<String> = fs::read_to_string(&args_file)
        .expect("read args")
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(args.len(), 15, "unexpected argument list: {args:?}");
    assert_eq!(args[0], "exec");
    assert_eq!(args[1], "--ephemeral");
    assert_eq!(args[2], "--sandbox");
    assert_eq!(args[3], "read-only");
    assert_eq!(args[4], "--ignore-user-config");
    assert_eq!(args[5], "--skip-git-repo-check");
    assert_eq!(args[6], "--color");
    assert_eq!(args[7], "never");
    assert_eq!(args[8], "--cd");
    assert_eq!(args[10], "--output-schema");
    assert_eq!(args[12], "--output-last-message");
    assert_eq!(args[14], "-");
    assert!(!args.iter().any(|arg| arg == "--no-subagents"));
    assert!(!args.iter().any(|arg| arg == "--ignore-rules"));

    assert_eq!(
        fs::read_to_string(&cwd_count_file)
            .expect("cwd count")
            .trim(),
        "0"
    );
    assert_eq!(
        fs::read_to_string(&cd_count_file).expect("cd count").trim(),
        "0"
    );
    assert_eq!(
        fs::read_to_string(&paths_distinct_file).expect("paths distinct"),
        "distinct"
    );

    let captured_schema: Value =
        serde_json::from_str(&fs::read_to_string(&schema_copy).expect("read schema"))
            .expect("valid schema json");
    assert_eq!(captured_schema, output_schema());

    let captured_stdin = fs::read_to_string(&stdin_file).expect("read stdin");
    assert_eq!(captured_stdin, brief(&evidence, context));
}

#[test]
fn successful_exit_with_missing_output_file_fails() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(temp.path(), "fake-codex-no-file", "cat >/dev/null\nexit 0");
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let err = review_with_config(&sample_evidence(), "", &config).unwrap_err();
    assert!(err.to_string().contains("without writing an output file"));
}

#[test]
fn successful_exit_with_empty_output_fails() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(
        temp.path(),
        "fake-codex-empty",
        r#"
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output-last-message) output_path="$2"; shift 2 ;;
        *) shift ;;
    esac
done
cat >/dev/null
printf '   \n\t  ' > "$output_path"
"#,
    );
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let err = review_with_config(&sample_evidence(), "", &config).unwrap_err();
    assert!(err.to_string().contains("empty"));
}

#[test]
fn successful_exit_with_malformed_outputs_fails_without_leaking_content() {
    let temp = TempDir::new().expect("tempdir");
    let cases = [
        (
            "markdown_fences",
            "```json\n{\"opportunity\":\"a\",\"compatibility\":\"b\",\"verify\":\"c\"}\n``` SECRET_FENCE_TOKEN",
            "not valid JSON",
        ),
        (
            "non_object",
            r#"["SECRET_ARRAY_TOKEN","b","c"]"#,
            "JSON object",
        ),
        (
            "missing_field",
            r#"{"opportunity":"a","compatibility":"b"}"#,
            "missing required field 'verify'",
        ),
        (
            "extra_field",
            r#"{"opportunity":"a","compatibility":"b","verify":"c","SECRET_EXTRA_KEY":"x"}"#,
            "unexpected fields",
        ),
        (
            "empty_field",
            r#"{"opportunity":"   ","compatibility":"b","verify":"c"}"#,
            "must be non-empty",
        ),
        (
            "non_string_field",
            r#"{"opportunity":"a","compatibility":["SECRET_VAL"],"verify":"c"}"#,
            "must be a string",
        ),
    ];

    for (name, payload, expected_err) in cases {
        let payload_file = temp.path().join(format!("{name}.payload"));
        fs::write(&payload_file, payload).expect("write payload");

        let bin = write_fake_codex(
            temp.path(),
            &format!("fake-{name}"),
            &format!(
                r#"
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output-last-message) output_path="$2"; shift 2 ;;
        *) shift ;;
    esac
done
cat >/dev/null
cp '{}' "$output_path"
"#,
                payload_file.display()
            ),
        );

        let config = ReviewerConfig::new()
            .with_binary(bin)
            .with_timeout(Duration::from_secs(5));
        let err = review_with_config(&sample_evidence(), "ctx", &config).unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains(expected_err),
            "case {name}: expected '{expected_err}' in '{msg}'"
        );
        assert!(!msg.contains("SECRET_FENCE_TOKEN"));
        assert!(!msg.contains("SECRET_ARRAY_TOKEN"));
        assert!(!msg.contains("SECRET_EXTRA_KEY"));
        assert!(!msg.contains("SECRET_VAL"));
    }
}

#[test]
fn oversized_field_and_oversized_output_file_fail() {
    let temp = TempDir::new().expect("tempdir");

    let long_field = "x".repeat(MAX_FIELD_CHARS + 1);
    let long_json = json!({
        "opportunity": long_field,
        "compatibility": "No breaking changes observed.",
        "verify": "Run a smoke test."
    })
    .to_string();
    let long_file = temp.path().join("long-field.json");
    fs::write(&long_file, &long_json).expect("write long json");

    let bin_field = write_fake_codex(
        temp.path(),
        "fake-long-field",
        &format!(
            r#"
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output-last-message) output_path="$2"; shift 2 ;;
        *) shift ;;
    esac
done
cat >/dev/null
cp '{}' "$output_path"
"#,
            long_file.display()
        ),
    );
    let config = ReviewerConfig::new()
        .with_binary(bin_field)
        .with_timeout(Duration::from_secs(5));
    let err = review_with_config(&sample_evidence(), "", &config).unwrap_err();
    assert!(err.to_string().contains("exceeded maximum length"));

    let huge_file = temp.path().join("huge.bin");
    fs::write(&huge_file, vec![b'a'; 70 * 1024]).expect("write huge file");
    let bin_huge = write_fake_codex(
        temp.path(),
        "fake-huge-output",
        &format!(
            r#"
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output-last-message) output_path="$2"; shift 2 ;;
        *) shift ;;
    esac
done
cat >/dev/null
cp '{}' "$output_path"
"#,
            huge_file.display()
        ),
    );
    let config = ReviewerConfig::new()
        .with_binary(bin_huge)
        .with_timeout(Duration::from_secs(5));
    let err = review_with_config(&sample_evidence(), "", &config).unwrap_err();
    assert!(err.to_string().contains("exceeded maximum allowed size"));
}

#[test]
fn nonzero_exit_does_not_leak_prompt_stdout_stderr_or_credentials() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(
        temp.path(),
        "fake-codex-fail",
        r#"
echo "LEAK_STDOUT_OPENAI_KEY=sk-test-secret-999"
echo "LEAK_STDERR_TOKEN=bearer-secret-888" >&2
cat
exit 2
"#,
    );

    let evidence = json!({
        "from": "0.178.0",
        "secret_evidence_marker": "LEAK_EVIDENCE_777"
    });
    let context = "LEAK_CONTEXT_666";
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let err = review_with_config(&evidence, context, &config).unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("exited with status 2"), "got: {msg}");
    for forbidden in [
        "LEAK_STDOUT_OPENAI_KEY",
        "sk-test-secret-999",
        "LEAK_STDERR_TOKEN",
        "bearer-secret-888",
        "LEAK_EVIDENCE_777",
        "LEAK_CONTEXT_666",
        "OPERATING RULES",
    ] {
        assert!(
            !msg.contains(forbidden),
            "error leaked forbidden marker '{forbidden}': {msg}"
        );
    }
}

#[test]
fn timeout_kills_hung_process_promptly() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(temp.path(), "fake-codex-hang", "exec sleep 10");
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_millis(150));

    let start = Instant::now();
    let err = review_with_config(&sample_evidence(), "", &config).unwrap_err();
    let elapsed = start.elapsed();

    assert!(err.to_string().contains("timed out"));
    assert!(
        elapsed < Duration::from_secs(2),
        "timeout took too long: {elapsed:?}"
    );
}

#[test]
fn missing_executable_fails_cleanly() {
    let config = ReviewerConfig::new()
        .with_binary("/nonexistent/unflagged-fake-codex-binary")
        .with_timeout(Duration::from_secs(5));

    let err = review_with_config(&sample_evidence(), "SENSITIVE_CTX_MARKER", &config).unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("failed to launch codex executable"));
    assert!(!msg.contains("SENSITIVE_CTX_MARKER"));
}

#[test]
fn bad_inputs_are_rejected_before_spawning_subprocess() {
    let temp = TempDir::new().expect("tempdir");
    let marker = temp.path().join("was-spawned");
    let bin = write_fake_codex(
        temp.path(),
        "canary-codex",
        &format!("touch '{}'\nexit 0", marker.display()),
    );
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    // Also verify default config and direct `review()` bad-input guard without invoking real codex.
    assert_eq!(ReviewerConfig::default().binary(), Path::new("codex"));
    assert_eq!(ReviewerConfig::default().timeout(), DEFAULT_TIMEOUT);
    assert!(review(&json!(null), "").is_err());
    assert!(review(&json!({}), "").is_err());

    let bad_evidences = [
        json!(null),
        json!(true),
        json!(42),
        json!("not-an-object"),
        json!(["not-an-object"]),
        json!({}),
        json!({"blob": "a".repeat(MAX_EVIDENCE_BYTES + 1)}),
    ];

    for evidence in bad_evidences {
        assert!(
            review_with_config(&evidence, "", &config).is_err(),
            "expected bad evidence to be rejected"
        );
    }

    assert!(review_with_config(&sample_evidence(), "bad\0context", &config).is_err());
    assert!(
        review_with_config(
            &sample_evidence(),
            &"c".repeat(MAX_CONTEXT_BYTES + 1),
            &config
        )
        .is_err()
    );

    let zero_timeout = ReviewerConfig::new()
        .with_binary(config.binary())
        .with_timeout(Duration::ZERO);
    assert!(review_with_config(&sample_evidence(), "", &zero_timeout).is_err());

    let empty_bin = ReviewerConfig::new().with_binary("");
    assert!(review_with_config(&sample_evidence(), "", &empty_bin).is_err());

    assert!(
        !marker.exists(),
        "subprocess must not be spawned on bad input"
    );
}

#[test]
fn shell_metacharacters_in_inputs_are_not_evaluated() {
    let temp = TempDir::new().expect("tempdir");
    let pwned = temp.path().join("pwned");
    let stdin_file = temp.path().join("stdin.txt");

    let bin = write_fake_codex(
        temp.path(),
        "fake-codex-metachars",
        &format!(
            r#"
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output-last-message) output_path="$2"; shift 2 ;;
        *) shift ;;
    esac
done
cat > '{}'
cat > "$output_path" <<'EOF'
{{"opportunity":"None evidenced.","compatibility":"None evidenced.","verify":"Verify runtime behavior."}}
EOF
"#,
            stdin_file.display()
        ),
    );

    let injection = format!(
        "$(touch '{}') `touch '{}'` ; touch '{}'",
        pwned.display(),
        pwned.display(),
        pwned.display()
    );
    let evidence = json!({
        "raw_help": injection,
        "from": "0.178.0",
        "to": "0.179.0"
    });
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let res = review_with_config(&evidence, &injection, &config).expect("review succeeds");
    assert_eq!(res["opportunity"], "None evidenced.");
    assert!(!pwned.exists(), "shell metacharacters must never execute");

    let received = fs::read_to_string(&stdin_file).expect("read stdin");
    assert_eq!(received, brief(&evidence, &injection));
}

#[test]
fn timeout_with_large_prompt_does_not_deadlock_stdin() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(temp.path(), "fake-codex-large-hang", "exec sleep 10");
    let large_evidence = json!({
        "from": "0.178.0",
        "to": "0.179.0",
        "blob": "z".repeat(128 * 1024)
    });
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_millis(150));

    let start = Instant::now();
    let err = review_with_config(&large_evidence, "", &config).unwrap_err();
    let elapsed = start.elapsed();

    assert!(err.to_string().contains("timed out"));
    assert!(
        elapsed < Duration::from_secs(2),
        "large-prompt timeout took too long: {elapsed:?}"
    );
}

#[test]
fn signal_terminated_process_fails_cleanly() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(temp.path(), "fake-codex-sigkill", "kill -9 $$");
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let err = review_with_config(&sample_evidence(), "SENSITIVE_SIGNAL_CTX", &config).unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("terminated by a signal"), "got: {msg}");
    assert!(!msg.contains("SENSITIVE_SIGNAL_CTX"));
}

#[test]
fn invalid_utf8_output_file_fails_cleanly() {
    let temp = TempDir::new().expect("tempdir");
    let bin = write_fake_codex(
        temp.path(),
        "fake-codex-bad-utf8",
        r#"
output_path=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output-last-message) output_path="$2"; shift 2 ;;
        *) shift ;;
    esac
done
cat >/dev/null
printf '\377\376\375' > "$output_path"
"#,
    );
    let config = ReviewerConfig::new()
        .with_binary(bin)
        .with_timeout(Duration::from_secs(5));

    let err = review_with_config(&sample_evidence(), "", &config).unwrap_err();
    assert!(err.to_string().contains("UTF-8"));
}
