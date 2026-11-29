# DF-model-row-names-its-run: a model row names the run or root it counts

**Decision.** A root's model rows are grouped per distinct (run, `state`,
`model`, harness) of its invocation records, and each row carries a
`subject`: the run selector its records' `run_id` names, or the root selector
when they name none. Text prints the subject after the harness; the models
sort key ends in it. A newer capture of the root still replaces all of that
root's rows, so a run dropped from the newer capture leaves no stale row. A
row kept before this decision names its root as `subject`.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)
[§FS-trace.4](../../../requirements.md#4-text) [§FS-trace.5](../../../requirements.md#5-json)

**Why.** A run query reaches its root, so its answer carried the whole
root's model rows with nothing to say so: run `r1` read the invocations and
spend of every run, and two roots of one work printed rows that looked
identical. Naming what each row counts, rather than filtering by the query,
keeps one answer per component (the run's siblings are in it as nodes too),
adds one field instead of two because a run selector already names its
root, and keeps a run's own records apart from its siblings' without
averaging or double-counting
([§FS-coverage.6](../../../requirements.md#6-models-and-cost)). The PR block's `Histor-Model` lines are left
as they were, one per row, so no new identifier reaches a pull request body.
