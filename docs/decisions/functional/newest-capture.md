# DF-newest-capture: the newest capture is the artifacts

**Decision.** Trace reads artifact rows the way it reads coverage rows:
oldest first, per top-level directory of a reached record's tree (the item a
capture holds, such as a root, a workspace, a revision or an archive), with
the paths a newer reached record names under that directory, held or not,
replacing an older record's. Rows of one record stay side by side. A
re-captured item answers with what its newest capture holds; an older
capture's rows answer with `--at` that capture's record.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.5](../../../requirements.md#5-json) [§DF-newest-coverage](newest-coverage.md#df-newest-coverage-the-newest-observation-is-the-coverage)

**Why.** A rhei root kept, changed and kept again answered with both
versions of a changed file as two `present` rows, and with a file the second
capture no longer held still `present`, and nothing said which capture was
current. Each capture of an item is a whole snapshot of it, so the newest one
is what the item holds as of the cut; the older captures stay in the chain,
and their bytes stay gaps when missing. Keying on the top-level directory
reuses the item identity the tree already has and adds no field, state or
option, and the cut fixes which record is newest, so the same chain prefix
still gives the same bytes.

**Alternatives.** A `record` field on every artifact row would keep every
version listed but changes every answer's shape and still leaves the reader
to work out which capture is current; it was rejected.
