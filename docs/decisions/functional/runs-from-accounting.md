# DF-runs-from-accounting: a root establishes its runs and their tasks as run attributes

**Decision.** A keep of a rhei root relates every run its held records name
`part-of` the root, with basis `recorded`: each `run_id` of an invocation
record under `runtime/accounting/invocations/`, and the `id` of
`runtime/run.json`. The evidence is the record that names the run, its first
invocation record by path, else `runtime/run.json`. The run node's `tasks`
attribute lists the distinct `task_id`s its invocation records name, sorted.
Each accounting-named session is also `part-of` the run its invocation record
names. A task is no node of its own. [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)

**Why.** Rhei alone must establish runs and tasks, yet a root keep held their
records as bytes only, so a run selector answered with a bare node and a trace
of the root's work showed no run. The run ids and task ids are rhei's own
retained producer keys, so the relations join by key, never by time or
directory ([§FS-sources.2](../../../requirements.md#2-joining)), and they follow from held bytes, so the same
question gives the same answer. A task node would need a new selector form
and node kind for facts a run's attributes already carry; the run, its
sessions and its reviews remain the nodes trace walks.
