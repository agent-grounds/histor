# DF-verifier-not-run: a verifier that cannot be started leaves the witness unavailable

**Decision (E2E r2).** `invalid_signature` means the pinned verifier ran and
did not exit 0. A pinned program that cannot be started, such as a file
without the execute bit or one the system will not execute, never ran: verify
leaves the witness `unavailable`, as a pin mismatch or a program that is not an
absolute path does, and reports no `witness_invalid_signature` finding. It
never authenticates the checkpoint, so `--require-witness` still fails.
[§FS-witness.4](../../../requirements.md#4-verifying)

**Amended (E2E r3).** A verifier that never ran costs only authentication.
`unavailable` replaces only an `equal` or `behind` state, the verdicts the
verifier could have vouched for; a checkpoint naming another record at its
`seq` stays `conflict`, with its `witness_conflict` finding, exactly as an
`ahead` or `foreign` one, decided before the verifier, already stays failing.
A chain that the checkpoint contradicts fails whether or not the verifier can
be started.

**Why.** A failing finding that says the verifier rejected the checkpoint sends
the reader to the checkpoint and the chain, when the fault is the verifier's
installation. Keeping `invalid_signature` for a verdict the verifier actually
gave keeps each state one cause: `unavailable` is "no evidence", and only a
verifier's own answer can make a checkpoint that agrees with the chain fail. A
conflict is evidence without the verifier: the chain itself disagrees with it,
so turning it into "no evidence" would let a broken installation hide a
replaced chain. The cost is that a broken
verifier no longer fails a plain verify; it fails `--require-witness`, which
is where missing evidence is meant to fail
([§DF-local-verify](local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports)).
