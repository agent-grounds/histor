# AR-witness: checkpoints are compared locally and published outward

`src/witness/` holds the checkpoint payload. [§FS-witness](../../requirements.md#fs-witness-an-outside-checkpoint-of-the-chain)

1. `checkpoint.rs` builds the payload and compares a supplied checkpoint with
   the local chain, yielding the verify states. It never reads the network.
   [§FS-witness.1](../../requirements.md#1-payload) [§FS-witness.4](../../requirements.md#4-verifying)
2. `publish.rs` publishes under `append-only` and `git-backup` and records
   `witness/last-published.json`; a failure is reported after custody, never
   instead of it. [§FS-witness.3](../../requirements.md#3-publishing)
