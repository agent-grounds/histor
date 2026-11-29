# DF-no-producer-is-partial: a scope with no producer source never answers complete

**Decision (D25).** When the policy an answer grades by enrolls no producer
source (`sources.rhei` not true and `sources.agents` empty), trace requires
`producer-sources` for each work, adds its coverage row in state
`not_enrolled` and a `missing_required` gap, and the answer is `partial`.
[§FS-scope-file.2](../../../requirements.md#2-generic-defaults) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** `histor init` without `--sources` writes no `[coverage]` table, so
nothing was required and a bound work answered `complete` although histor
could not have held anything about how its code was made. Honest absence
means the answer says so. Deriving the row from the retained policy's
`sources` keeps the generic scope file unchanged, works for policies already
retained, and gives the same bytes for the same chain prefix; no new state or
gap code is added.
