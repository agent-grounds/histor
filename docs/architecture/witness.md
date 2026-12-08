# AR-witness: checkpoints are compared locally and published outward

`src/witness/` holds the checkpoint payload. [§FS-witness](../../requirements.md#fs-witness-an-outside-checkpoint-of-the-chain)

1. `checkpoint.rs` builds the payload and compares a supplied checkpoint with
   the local chain, yielding the verify states. It never reads the network.
   [§FS-witness.1](../../requirements.md#1-payload) [§FS-witness.4](../../requirements.md#4-verifying)
2. `publish.rs` publishes under `append-only` and `git-backup` and records
   `witness/last-published.json`; a failure is reported after custody, never
   instead of it. [§FS-witness.3](../../requirements.md#3-publishing)
3. `verifier.rs` runs a pinned verifier program on one file, with a signed
   statement's signature beside it at that path plus `.sig`, the runner that
   the witness, the epoch control and the replica's acknowledgements share.
   [§FS-witness.4](../../requirements.md#4-verifying) [§FS-replica.2](../../requirements.md#2-enrollment) [§FS-replica.10](../../requirements.md#10-erasure-at-home)
4. A replica's checkpoints are published by the site's signer, an external,
   authenticated publisher outside histor: `publish.rs` never publishes for
   a replica, and verify reads the signer's witness file like any other.
   [§FS-replica.12](../../requirements.md#12-outside-evidence)
