# DF-unheld-revision-restore: a revision no record holds is a gap, not a receipt

**Decision.** When the query names a revision and no reached record lists it
as an item whose status is `held` or `held_dependent`, restore treats its
bytes as missing: without `--allow-partial` it refuses with `bytes_missing`
and publishes nothing; with it, `manifest.json` carries a `missing_required`
gap whose subject is the revision's target, the result's item is `unheld`, and
the receipt is `null`. A revision that was only linked, or observed under a
`warn` policy, is reached through its record but holds no bytes.
[§FS-restore.5](../../../requirements.md#5-missing-bytes)
[§FS-restore.1](../../../requirements.md#1-forms)
[§FS-output.3](../../../requirements.md#3-historresultv1)

**Why.** A receipt names a record that confers custody
([§FS-model.3](../../../requirements.md#3-receipts)). A `link` record is a
declaration: its own receipt is `null`, so a restore that reaches only it
cannot answer `held` and name it as a receipt, and an empty tree with no gap is
an empty substitute, which `--allow-partial` forbids. Missing a work is a gap
in the explanation and never refuses
([§DF-restore-held-bytes](restore-held-bytes.md#df-restore-held-bytes-restore-exports-what-is-held-with-or-without-a-work));
missing the bytes the query asks for is a gap in the export, and refuses like
an erased bundle or a missing bundle base, as git refuses to check out a
commit it does not have.

**Alternatives.** Publishing the empty tree with the gap and exit 0 would read
the same question as complete or partial depending on a flag nobody passed.
Applying the rule to every revision the walk reaches would refuse a work's
restore over a revision it merely links; only the query's own revision is
what the caller asked for.
