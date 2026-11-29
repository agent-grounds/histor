# DF-uncovered-agent-task-is-a-gap: an agent task no invocation record covers is a named accounting gap

**Decision.** A root's held agent spawn records are reconciled against its
invocation records, by task. A spawn record is a JSON file directly under
`runtime/spawns/`; it is an agent spawn when it is a JSON object whose `kind`
is `agent` and whose `task` is a string, whatever its exit code or ending. An
agent task is covered when some invocation record of the root names it as its
`task_id`. When any is not, the root's `accounting` row is a `gap` with reason
`N of M agent tasks without invocation records: T1, T2`, where M counts the
distinct agent tasks, N the uncovered ones, and the uncovered tasks follow
sorted. With unreadable invocation records too, both reasons are given, that
one first, joined by `; `. A program spawn writes no invocation record and a
spawn record that is not an agent spawn reconciles nothing. The run's `tasks`
attribute stays the invocation records' `task_id`s
([§DF-runs-from-accounting](runs-from-accounting.md#df-runs-from-accounting-a-root-establishes-its-runs-and-their-tasks-as-run-attributes)).
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)
[§FS-sources.5](../../../requirements.md#5-prompts) item 3
[§FS-coverage.1](../../../requirements.md#1-coverage-states)

**Why.** rhei writes a spawn record for every worker it spawned, while an
invocation record is written by the invocation it measures, so an agent whose
record was never written, as a profile with no extractor, left the root's
accounting `present` and its task unnamed anywhere: a reader would conclude
the run had fewer participants. Listing the task among the run's `tasks` would
mix two producers' facts into one attribute; the gap keeps the run's facts
the accounting's and names what it misses. The check runs one way, as rhei's
own reconciliation does: it can find that accounting is missing, never that
nothing is. It joins by rhei's task key, never by time, and reads only held
bytes, so the same question gives the same answer. Matching per attempt
would need rhei's invocation identity format, a larger surface than the gap a
reader needs; one covered attempt of a task covers it.
