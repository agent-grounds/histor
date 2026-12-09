# DF-record-names-its-own-start-record: an invocation record is judged by its own start record, and one that names none or another's is a gap

**Decision.** An invocation record's own start record is the held start
record, the root's or its Panta project's, that names the record's
`invocation_id`, is an agent's (`kind` `agent`), and names the record's
`task_id` and `state`. Only that one judges the record: its model
([§DF-model-matches-its-start-record](model-matches-its-start-record.md#df-model-matches-its-start-record-an-invocation-record-whose-model-its-start-record-did-not-hand-is-a-gap)), the transcript its session is held
from ([§DF-transcript-chosen-by-its-start-record](transcript-chosen-by-its-start-record.md#df-transcript-chosen-by-its-start-record-among-copies-of-a-transcript-the-sessions-own-is-held-or-none),
[§DF-transcript-inside-its-start-record](transcript-inside-its-start-record.md#df-transcript-inside-its-start-record-a-transcript-its-start-record-rules-out-is-none-of-the-sessions)), and, as any agent start record, the
prompt the invocation was handed
([§DF-every-invocation-has-its-start-record](every-invocation-has-its-start-record.md#df-every-invocation-has-its-start-record-rhei-prompts-is-graded-per-agent-invocation)). A keep adds a reason to the
root's `accounting` row, which is then a `gap`, for each record that cannot
be judged so although the root holds what would judge it: `N of M
invocation records name no invocation id: P1, P2` when a record names no
`invocation_id` while a held start record names one, and `N of M invocation
records name the start record of another invocation: P1, P2` when held
start records name the record's `invocation_id` but none of them is its
own. Each such record counts in its model row under no model, `null`, which
the PR block prints `unknown`. A record whose `invocation_id` no held start
record names stays the `rhei-prompts` row's gap, and its model is claimed.
[§FS-sources.5](../../../requirements.md#5-prompts) item 3 [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** Every check of a record against its start record found the start
record through the record's own `invocation_id`, and nothing checked that
the start record found was the record's. A record rewritten before any keep
held it escaped them all with one edit: with its `invocation_id` deleted, no
start record judged its model, no store or project judged its session,
`rhei-prompts` did not count it, and a spawn record took it as answered by
task alone, so a pull request traced `complete` with its block naming a
model that never ran its review. Pointed at a program's start record, it was
counted as started though a program records no agent's prompt, its model
went unjudged because only an agent's start record hands one, and its
session was judged by the program's directory. Pointed at another agent's,
it took that invocation's model and directory as its own.

rhei has written `invocation_id`, `task_id` and `state` on every invocation
record since its first accounting record, and `kind`, `invocation_id`,
`task_id` and `state` on every start record since its first; it writes a
record's start record before the spawn and the record after it, from the
one identity whose `invocation_id` spells the task and state too. So a
record that names none of its invocation, or names one whose start record
is a program's or another task's or state's, was not written that way. On
the machine this was written on, every one of the 249 invocation records
that an agent start record names agrees with it on all three, and every
record naming no `invocation_id` is a hand-written test fixture.

**Why only where a start record names an id.** The check needs something to
judge by. A root none of whose start records names an `invocation_id`, as a
root made before rhei recorded evidence or the phase-1 packs ([§FS-acceptance.5](../../../requirements.md#5-fixture-packs)),
which were written by hand with records that name none, holds nothing a
record's identity could be compared with, and its prompts are already a gap
([§DF-absent-evidence-is-a-gap](absent-evidence-is-a-gap.md#df-absent-evidence-is-a-gap-a-root-that-recorded-nothing-is-a-gap-not-not_applicable)). An attacker who deletes the id from every
start record of a root as well rewrites the evidence itself, which is
believed ([§DF-transcript-inside-its-start-record](transcript-inside-its-start-record.md#df-transcript-inside-its-start-record-a-transcript-its-start-record-rules-out-is-none-of-the-sessions)).

**Limits.** A record pointed at another attempt of its own task and state
names a start record that is its own by these facts, so it is judged by
that attempt's model and directory. A start record rewritten with its
record is believed. An agent start record held while its agent still runs,
which no record names yet, is no gap: rhei writes the record only when the
agent ends.

**Alternatives.** Grading every agent invocation record whose own start
record is missing as an `accounting` gap was rejected: a record of a run made
before rhei recorded evidence has none, which `rhei-prompts` already
reports, and a second gap would say nothing new. Grading every record naming
no `invocation_id`, wherever it is, was rejected for now: it changes the
frozen answers of the phase-1 packs, whose records name none.
