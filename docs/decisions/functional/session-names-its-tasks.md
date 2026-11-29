# DF-session-names-its-tasks: a session names the tasks it ran, and a model row its sessions in text

**Decision.** A keep of a rhei root records, beside each run's `tasks`, a
`tasks` attribute for every session its held invocation records name: the
distinct `task_id`s of those records, sorted, and no attribute when they
name none. Text trace prints a model row's
`prompts` and `transcripts` after its counts, as any list of names prints
([§DF-text-string-lists](text-string-lists.md#df-text-string-lists-trace-text-prints-a-list-of-names-not-its-count)), and leaves an empty list out. JSON keeps its shape.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish) [§FS-trace.4](../../../requirements.md#4-text)

**Why.** A run node lists all its tasks and every session of the run is
`part-of` it, so "which session ran task round-2?" had no answer: the session
node carried no attributes, and the one model row of the run listed its
sessions in JSON only. The task ids are rhei's own retained producer keys
read from held bytes, as the run's are ([§DF-runs-from-accounting](runs-from-accounting.md#df-runs-from-accounting-a-root-establishes-its-runs-and-their-tasks-as-run-attributes)), so the
same question still gives the same answer. Recording them on the root's body,
where the run's tasks already live, keeps the session's own capture
unchanged, and leaving out an empty list keeps the body of a root whose
records name no task as it was.

**Alternatives.** A task node was rejected for the reason the run's
decision gives: a new selector form and node kind for a fact an attribute
carries. Splitting model rows per session was rejected: the row's key is
(`state`, `model`, harness), and its counts are the root's spend.
