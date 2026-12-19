# Run Unflagged

[Home](../README.md) · [Automation](integration.md) · [Verify the example](evidence.md)

## Install

Use a recent stable Rust toolchain with Cargo. The first build downloads dependencies. Development and live checks have been exercised on macOS with Rust 1.100. Other platforms are unverified.

```sh
git clone https://github.com/rickhallett/unflagged.git
cd unflagged
cargo install --locked --path .
unflagged --help
```

Ensure Cargo’s bin directory is on your path. To run from the checkout without installing, replace `unflagged` with `cargo run --locked --` in any example.

## Run a review

```sh
unflagged demo
unflagged demo --context "Can we use one review script across mixed versions?"
```

The demo starts with a [recorded comparison](evidence.md). The final three judgements come from a new Codex call. Sign into your installed Codex CLI first. Both 0.178.0 and 0.179.0 have been exercised. A test of argument parsing cannot establish that delegation will actually stop. Try a representative job on a disposable target before changing shared scripts.

| Mode | What happens |
| --- | --- |
| `demo` or `explain` | Run a live review through Codex. Uses your account allowance. |
| `--facts` | Show the evidence alone. No model call. |
| `--brief` | Print the review prompt for another agent. No model call. |
| `--context "…"` | Supply a short description of the workflow for a review or brief. |
| `--trace` | Print elapsed milliseconds to stderr. |
| `--json` | Emit one [machine-readable report](integration.md). |

## Find pending updates

```sh
unflagged check
unflagged check claude
unflagged check --state ./agent-versions.json
```

Each scan runs the selected installed commands with `--version`. The current adapters know Codex, Claude Code and Pi. They check the active executable against `mise which` and its versioned installation directory before asking `mise latest` for the stable version. This uses mise’s registry and cache. Stable versions have three numeric components. A project pin may intentionally differ from the latest.

Run in an environment you trust. A wrapper, unsupported install method, ambiguous version or failed lookup returns an unknown result. Use explicit versions below if you use another manager.

With `--state`, the first scan prints a baseline. Repeat the same command to see only changes. Point it at a dedicated file in an existing directory and use one writer per file. The [automation guide](integration.md) explains how to schedule it.

## Read what changed

```sh
unflagged explain claude
unflagged explain codex --from 0.178.0 --to 0.179.0 --facts
unflagged explain pi --from 1.9.0 --to 1.10.0 --brief
```

Without explicit versions, the tool needs a verified pending update. With both endpoints supplied, you can review a range without installing the target agent. The reviewer still needs Codex unless you choose `--facts` or `--brief`.

The CLI uses `curl` to request the 30 most recent releases from the public GitHub API for [Codex](https://github.com/openai/codex/releases), [Claude Code](https://github.com/anthropics/claude-code/releases) or [Pi](https://github.com/earendil-works/pi/releases). It keeps stable releases after the starting version through the target, including intermediate releases. Drafts and previews do not qualify but can occupy space in the window. Examples age out. If either endpoint is absent, choose a more recent range. Missing notes, a rate limit, or too much text for one review produce an error. A vendor may omit changes or withdraw releases.

## Compare two captures

Save successful help output for the same subcommand on each version. Check exit codes before using the files.

```sh
unflagged diff before.txt after.txt --command "codex exec"
unflagged diff before.txt after.txt --command "codex exec" --review \
  --context "Our jobs run without anyone at the keyboard."
```

The first command compares local files only. The second sends the command label and option changes for review. The label is descriptive text. It is never executed. The [parser notes](evidence.md) explain which changes a help diff misses.

## Privacy and failures

The review request includes the evidence, context and instructions. For release comparisons this includes public release text. For file comparisons the full files stay local. Keep personal data and secrets out of labels, context and flags. Shell history can retain arguments. Use `--brief` to inspect what would be sent.

The CLI starts an ephemeral, read-only Codex session in an empty temporary directory, ignores user configuration and asks for analysis without tools. This instruction is not an isolation guarantee. Codex authentication and service policies still apply. Treat release notes and model conclusions as untrusted. Reviews cannot authorise installs.

A review times out after 90 seconds. Empty, malformed, oversized and incomplete replies fail validation. If a review fails, check `codex --version` and sign-in, try `--facts`, or take `--brief` to your own reviewer. Unflagged does not substitute a stored recommendation.
