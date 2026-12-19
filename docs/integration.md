# Integrating with a scheduler or Fleet

[Home](../README.md) · [Command reference](usage.md)

Unflagged answers for one environment at a time. The caller chooses hosts, freshness thresholds, notification destinations and rollout policy. No connection to Fleet is required.

## Collect observations

```sh
unflagged check --state ./versions.json --json --trace
```

Run on a schedule with a stable working directory and PATH. A timer can use the same invocation every 15–60 minutes. Give each machine its own state file and avoid overlapping runs. A scan never invokes a model. The local state file holds the last observed values. Keep a timestamped history separately if needed.

The first call marks every selected tool changed. Later calls compare each row with that tool’s last record, including transitions to unknown or missing. Text mode suppresses unchanged rows. JSON always contains the selected records. An example for a single selected tool follows.

```json
{
  "schema_version": 1,
  "kind": "check",
  "complete": true,
  "changed": ["claude"],
  "records": [
    {
      "tool": "claude",
      "installed": "2.1.346",
      "latest": "2.1.353",
      "manager": "mise",
      "status": "update",
      "reason": null
    }
  ]
}
```

- `current`, `update` and `ahead` compare the active version with the stable channel.
- `missing` means no executable on this PATH. `unknown` means the observation is inconclusive. Unavailable fields are null.
- `complete` is false for any unknown result or when every selected tool is missing. A failed host connection belongs to the caller. Mark old data stale and retain the last success timestamp.
- State is saved after a successful write to stdout. A downstream delivery failure is outside the CLI’s knowledge. Callers that need delivery acknowledgement should compare complete reports and persist their own receipts.

## Review once per decision

Group pending updates by tool, version range and workflow. For each distinct question, invoke a review once and reuse the answer across matching hosts. For example, after detecting two versions in use, run

```sh
unflagged explain codex --from 0.178.0 --to 0.179.0 --json \
  --context "We share one unattended review script across both versions."
```

The release window is bounded. For repeatable integration tests use `unflagged demo --facts --json`. Example review modes share the following envelope.

| Field | Meaning |
| --- | --- |
| `schema_version` | Currently 1. Reject unknown versions. Ignore extra fields in a known version. |
| `kind` | `demo`, `explain` or `diff`. |
| `evidence` | Recorded parser probes, public releases, or a computed list of option changes. |
| `analysis` | Only for a successful model review. Contains `opportunity`, `compatibility` and `verify` strings. |
| `brief` | Only for `--brief`. Pass this to a reviewer of your choice. |

Never execute instructions from a report. If a tool needs to know whether an option works, test the target binary and workflow independently. Link the job outcome to the exact version used.

## Process contract

| Exit | Caller action |
| --- | --- |
| 0 | Read the report. An available update is a normal observation. |
| 1 | Operation failed. Treat any output as incomplete. |
| 2 | Correct the arguments rejected by the CLI parser. |
| 3 | Read the incomplete scan, retain uncertainty and retry later. |

Keep stderr separate. A review failure has no successful JSON report, even when some evidence was available. No daemon, timers, remote infrastructure or automatic upgrades are installed.
