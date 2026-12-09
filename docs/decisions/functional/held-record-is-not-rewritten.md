# DF-held-record-is-not-rewritten: an invocation record held with other bytes before is a conflict, and the first bytes stay its rows

**Decision.** When a reached capture of a rhei root holds other bytes at an
invocation record path than an older reached capture of the same root held
there, trace reports a `record_rewritten` gap with the root as `subject`,
the path and the record that first held it in its `detail`, and the
rewriting record and object as its evidence. The root's model rows are then
those of its newest capture before the first that rewrote a record, not the
newest capture's. [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish) [§FS-trace.6](../../../requirements.md#6-gap-codes)

**Why.** A root's model rows come from its invocation records, and the
newest capture of the root replaced every older row, which is right for a
root that only grows: rhei writes one record per attempt and never rewrites
it, so a newer capture holds the same records and more, and counting the
newest alone never counts spend twice. But the records sit in the plan's
`runtime/`, inside a checkout a later state's agent works in, so anything
with write access could rewrite one: the next keep replaced the rows, and a
merged pull request's block named a model that never ran, or credited a
session from another plan, with the trace `complete`, although histor still
held the record's first bytes. Those first bytes are what rhei wrote, so a
difference is a rewrite, not news.

**Why the rows before the rewrite.** The rewriting capture's rows answer
from the rewritten bytes, so they cannot stand; and a capture's rows cannot
be split by record, because a row counts several. The rows held before the
first rewrite answer from records rhei wrote. Invocations recorded after
that capture are left out of the rows, but the answer is partial with the
gap naming why, so nothing is claimed complete that is not.

**Why at trace time.** The first bytes may be held by a capture of another
keep, of another scope's run, or of a record the walk reaches only through a
work; trace reads them all, in chain order, so the conflict is found
whichever keep wrote the second capture, and an older vault whose captures
predate this rule is judged the same way. A record rewritten before any keep
held it is caught by its start record instead
([§DF-model-matches-its-start-record](model-matches-its-start-record.md#df-model-matches-its-start-record-an-invocation-record-whose-model-its-start-record-did-not-hand-is-a-gap)).

**Alternatives.** Refusing the second capture at keep time was rejected: the
rest of the root, its new records, prompts and sessions, would go unheld
because one file changed. Keeping the newest rows and only adding the gap
was rejected: the PR block lists model rows whatever the gap list says, so
it would still name the model that never ran.
