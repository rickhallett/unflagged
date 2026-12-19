# Codex evidence

`unflagged::demo()?` reads the embedded [structured capture](../tests/fixtures/codex.json).
It needs neither Codex nor a network connection.

To reproduce it with trusted binaries at
`~/.local/share/mise/installs/codex/{0.178.0,0.179.0}/bin/codex`, run

```sh
cargo test --locked --test evidence verify_capture -- --ignored --nocapture
```

The test checks versions, compares top-level help byte for byte and compares
long options in `exec` and `app-server`. It prints the observed JSON and checks
it against the fixture. Each invocation uses a temporary working directory
and Codex home, closed stdin and a five-second timeout.

Each probe puts the flag before `--help`. Acceptance requires exit 0 and the
same stdout as ordinary subcommand help. Rejection requires exit 2 and the
unexpected-argument diagnostic naming that flag. Other results fail the test.
The negative control uses an invented flag on both versions. These probes
measure parser behaviour only. No task or server is started.

## Comparing other captures

Read two successful plain-text help captures into strings, then call
`unflagged::compare_help(command, &before, &after)?`. It returns a sorted
`Vec<Change>` with serialisable `command`, `flag` and `kind` fields.

The parser recognises a long option at the start of a trimmed line, optionally
after a short alias. It ignores order, duplicate rows, descriptions, value
changes and short-only flags. Example lines beginning with a long option can
also match. Either input with no recognisable long options returns an error.
Check capture status separately. Text alone cannot detect a truncated capture.
