# What can I safely change in my agent workflow?

Start with one pair of real releases. Make the evidence inspectable and the consequence useful before adding coverage. A result can change the next step.

1. **Find a real difference.** Compare Codex 0.178.0 with 0.179.0, including commands below the top level. Prove that a reorder is quiet, a new flag appears and a broken probe stays unknown.
2. **Explain the consequence.** Show an operator what can change in a job and what might break. Keep observed facts, upstream claims and model inferences distinct. Check that a failed analysis cannot masquerade as success.
3. **Try it on a real installation.** Start with one machine. Compare the active executable with the version its manager offers. Give orchestration tools a versioned JSON interface and a way to use their own reviewer.
4. **Prove the first run.** Exercise a fresh checkout, deliberately fail a check, and verify that the documentation matches the output. Reconsider the next adapters based on evidence.

Keep installation and fleet-wide policy outside the read-only core. Review release packaging, automation and CI as the interface stabilises.
