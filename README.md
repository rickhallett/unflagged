<h1 align="center"><img src="assets/unflagged.svg" width="840" alt="Unflagged"></h1>

<p align="center"><strong>What changed in your coding agents, and what can you do differently?</strong></p>

You want quick code reviews to run without spinning up extra agents. Can you change the shared script today?

Two versions of Codex printed identical `--help`. One would reject the new command before the review even started.

```text
$ unflagged demo

Codex 0.178.0 → 0.179.0

  codex --help         unchanged
  codex exec           + --no-subagents
  codex exec           + --subagents
  codex app-server     + --log-dir

  Parser checks        rejected before · accepted after
  Release notes        separate approval for unsandboxed retries

OPPORTUNITY
On 0.179.0, the shared script can request no delegation for quick reviews
with --no-subagents, avoiding separate global configs per runner.

COMPATIBILITY
Codex 0.178.0 rejected both --subagents and --no-subagents in parsing probes,
so adding either flag unconditionally would break jobs on older runners.

VERIFY
Run a quick review with --no-subagents and subagents enabled in feature
settings to check whether delegation still occurs, since probes tested
parsing only.
```

**The decision** — try the flag on one upgraded runner. Keep the shared command compatible until the others catch up.

Unflagged pairs [measured changes](docs/evidence.md) with [release notes](https://github.com/openai/codex/releases/tag/rust-v0.179.0). Your signed-in Codex CLI then assesses the impact on your workflow. The example above is a real review, wrapped for readability. Each run generates a fresh answer.

## Try it

With Rust and a signed-in Codex CLI on your path, run this from the repository root.

```sh
cargo run --locked -- demo
```

Change the question to fit your team. The model sees your description and the evidence. A review uses your Codex allowance.

```sh
cargo run --locked -- demo --context "We run 80 unattended reviews overnight. What could stop the queue?"
```

## Check your own tools

| Question | Command after [installation](docs/usage.md#install) |
| --- | --- |
| Are Codex, Claude Code or Pi behind? | `unflagged check` |
| What did we miss across several releases? | `unflagged explain claude` |
| Did a flag disappear from our CLI? | `unflagged diff old.txt new.txt` |

Version checks use mise. Reviews can also use explicit versions. Unflagged never upgrades a tool.

[Usage and privacy](docs/usage.md) · [How the evidence was verified](docs/evidence.md) · [JSON and automation](docs/integration.md) · [Contributing](CONTRIBUTING.md)
