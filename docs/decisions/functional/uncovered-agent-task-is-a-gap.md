# DF-uncovered-agent-task-is-a-gap: an agent task no invocation record covers is a named accounting gap

**Decision.** A root's held agent spawn records are reconciled against its
invocation records, per attempt. A spawn record is a JSON file directly under
`runtime/spawns/`, or a Panta member's under `.panta/runtime/spawns/`; it is
an agent spawn when it is a JSON object whose `kind` is `agent` and whose
`task` is a string, whatever its exit code. An invocation record answers it
when it names the spawn's `task` as its `task_id` and its `invocation_id`
ends in `::move-<moves>::attempt-<attempt>` with the spawn's own `moves` and
`attempt`, its `state` the spawn's when both name one; where the record or
the spawn names no such attempt, as one rhei wrote before it numbered
attempts, any invocation record of the task answers it. A spawn whose
`ending` is `killed`, or whose `killed` count is above zero, is never
answered. When any agent spawn whose visit had no kill is not answered,
the root's `accounting` row is a `gap` with reason `N of M agent spawns
without invocation records: S1, S2`, where M counts the agent spawn
records, N those unanswered ones, and their tree paths follow sorted. A
spawn whose visit had a kill is a node of its own,
`rhei:<origin>/<root-id>/spawn/<record>`, `part-of` the root, with an
`accounting` gap `killed together with its run` whose subject it is. A root
whose own `runtime/spawns` is a symbolic link, or whose project's is there
but is not a real directory histor can list, omitted as `unlisted`, has the
reason `P is not a directory histor can list` on its row. With unreadable invocation records too, both
reasons are given, that one first, joined by `; `. A program spawn writes no
invocation record and a spawn record that is not an agent spawn reconciles
nothing. The run's `tasks` attribute stays the invocation records'
`task_id`s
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
bytes, so the same question gives the same answer.

**Amended: per attempt, kills included.** The first form joined by task, and
one covered attempt of a task covered it. An attempt killed together with
its run writes no invocation record: rhei writes only its spawn record, with
`ending` `killed`, and the attempt that resumes the visit rewrites that
record with the visit's `killed` count. Every agent task of a plan visits
several times, so a supervisor's tenth visit killed with its run was covered
by the nine before it, and the session it ran, with its transcript, was named
nowhere and graded by nothing, while a pull request that requires
`accounting-transcripts` traced `complete`. rhei's own reconciliation answers
a spawn by its task, state, move and attempt, so the identity format is
one rhei already relies on, and histor reads it from the
held records alone. A kill is never answered because no record can be written
for it later: the gap stays, as the session it names stays unheld. Listing the
spawn records by tree path rather than the tasks names which visit it was,
and the file name rhei gives a spawn names its task and state.

**Amended: a kill is a node of its own.** The kill was a reason on the
root's `accounting` row, and a newer capture's row for a subject replaces an
older one's. `rhei reset` sweeps a task's spawn records but keeps its
invocation records, so the next keep read the row `present` and the kill
was gone from every answer, though the session it ran may have committed
code the pull request ships. A spawn record that a symbolic link or an
unlistable directory hid was read as no spawn at all, with the same result;
naming such a directory in the record's `omitted` makes it part of the
capture's identity, so a keep that finds it is a new record.
A kill is final, so its gap needs no later row to close it: a subject only a
killed visit's capture names keeps its gap whatever later captures hold,
as an unnamed invocation's does
([§DF-unnamed-session-is-a-gap](unnamed-session-is-a-gap.md#df-unnamed-session-is-a-gap-an-agent-invocation-that-names-no-session-is-a-gap)).
An unanswered spawn with no kill stays a reason on the root's row: rhei
writes the spawn record when the agent exits and its invocation record only
after, so a keep between the two sees the spawn unanswered, and only a row
the next keep replaces can be closed again. Naming the subject by the spawn
record's file name names the visit, since every attempt of a visit rewrites
one record and a later visit of the state takes a new name; a reset that
reuses a name merges two killed visits into one gap at worst, and a visit
with no kill writes no row for it. A project whose `runtime/spawns` is
missing is read as none, as before: a member run on its own keeps its spawn
records in its root, and a rhei that predates spawn records writes none.
