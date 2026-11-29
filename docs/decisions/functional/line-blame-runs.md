# DF-line-blame-runs: a line answer maps each run of lines to its revision

**Decision.** A line query's `query.lines` carries `blame`: the runs of
consecutive lines git-blame-v1 attributes to one revision, as
`{end, revision, start}` in line order, and text prints each as
`blame <start>-<end> <revision>` in the selector section. The reach gaps,
`cause_unknown` and `work_unknown`, take each blamed revision as subject,
graded by the walk from that revision alone, rather than the query; status is
still graded on the whole answer. A human commit's line inside a range of a
kept agent commit therefore reads as its own revision, with the
`cause_unknown` row it gets when queried alone, and lines from two works name
two revisions whose `part-of` rows lead to two works. No new collection, gap
code or state.
[§FS-trace.5](../../../requirements.md#5-json) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.10](../../../requirements.md#10-resolving-the-query)

**Why.** The walk seeds every blamed revision into one component, so a
range's answer listed the revisions and the works they reach without saying
which line came from which: one reached work made the whole range read as
that work's, and a line no record reaches vanished into a `partial` answer.
Blame already computes the line-to-revision map; keeping it in the query
costs one field of an existing object, and the per-revision walk reuses the
closure the answer already runs, so the same question still gives the same
bytes.
