# DF-unplaced-witness: a given checkpoint is always read, even without a chain

**Decision (E2E r2).** Verify reads a `--witness-file` whenever one is given:
`not_configured` means only that the witness is off and no file was given. When
no `HEAD` record reads (`HEAD` missing, or naming a record that fails its
shape), the checkpoint cannot be placed on the chain: the state stays
`unavailable` and carries the checkpoint's `seq` and `head`, unless a known
scope makes it `foreign`. The chain findings already fail the run. The report's
`head` is the record `HEAD` names even when that record fails its checks, and
without a configured scope the identity is the genesis's, reached by following
each record's stored `parent`, so a broken `HEAD` record does not hide it.
[§FS-witness.4](../../../requirements.md#4-verifying)
[§FS-verify.2](../../../requirements.md#2-what-it-checks)
[§FS-output.4](../../../requirements.md#4-historverifyv1)

**Why.** A replaced `HEAD` record answered scope `null`, head `null` and
witness `not_configured`, so the checkpoint the person supplied, the one piece
of outside evidence about which chain is right, dropped out of the answer.
Placing it needs `HEAD`'s own record; reporting it unplaced, rather than
guessing `conflict` or `ahead` from records verify could not read, keeps the
smallest state table and gives the same bytes for the same vault.
