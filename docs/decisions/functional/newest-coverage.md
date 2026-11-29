# DF-newest-coverage: the newest observation is the coverage

**Decision.** Trace reads coverage rows the way it merges `attributes`:
oldest first, with the rows of a newer reached record for a
`(subject, source)` replacing an older record's. Rows of one record for the
same pair stay side by side. The answer shows, and grades, only the newest
observation of each pair.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.5](../../../requirements.md#5-json) [§FS-coverage.1](../../../requirements.md#1-coverage-states)

**Why.** A session kept once while its accounting named no transcript path,
and again once it did, answered with a `gap` and a `present` row for the same
subject and source, each with its own record as evidence, and nothing said
which was current. `(subject, source)` is already the coverage sort key, so
making it the row's identity adds no field, state or option; the cut fixes
which record is newest, so the same chain prefix still gives the same bytes.
