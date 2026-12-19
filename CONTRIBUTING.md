# Working on Unflagged

Start with [the decision this tool helps make](README.md) and [the milestones](docs/roadmap.md). Small changes are easiest to assess when they include a real command and a counterexample that would expose a false success.

## Local checks

Run from the repository root with a recent stable Rust toolchain including rustfmt and Clippy.

```sh
./scripts/verify
```

The default checks exercise the workspace, including the reviewer crate, without real model calls or live registry checks. Cargo may fetch build dependencies. Run `cargo test --workspace --locked --offline` after the first build to check without fetching crates.

| Extra check | Prerequisites |
| --- | --- |
| `cargo test --locked --test evidence verify_capture -- --ignored --nocapture` | [Both pinned Codex builds](docs/evidence.md) |
| `cargo test --locked --lib live_inventory -- --ignored --nocapture` | All three tools managed by mise and registry access |
| `cargo run --locked -- demo --trace` | Signed-in Codex, consumes a live review |
| `cargo run --locked -- explain claude --facts` | A pending update, curl and GitHub access |

## Review the output

Connect every displayed fact to the evidence. Test a malformed response as well as a successful one. For model changes, compare the action a reader would take, the risk they would avoid and the check they would run next. Exact wording can vary. Never commit local paths, credentials, private agent transcripts or raw user state.

Keep reports backwards compatible with the [integration contract](docs/integration.md). For a new source, include a small synthetic fixture, explain how to reproduce it, and show how missing or stale evidence appears. Include the commands run and remaining limits in the pull request.
