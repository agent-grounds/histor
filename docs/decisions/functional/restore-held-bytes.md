# DF-restore-held-bytes: restore exports what is held, with or without a work

**Decision (D39).** Anything held is an answer. Restore exports the bytes of
every record its walk reaches, so a revision, root or receipt record kept
without `--work` restores like one kept with it; it refuses with
`bytes_missing` only when the walk reaches no record. [§FS-restore.1](../../../requirements.md#1-forms)

**Why.** Restore is the recovery path, not a question about causes. A missing
work is a gap in the explanation, never in the bytes: refusing held bytes over
it would leave an unbound pre-push capture or a disposal made without `--work`
held yet unrecoverable.
