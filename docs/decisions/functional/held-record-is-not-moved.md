# DF-held-record-is-not-moved: an invocation record gone from its path, or held again at another, is a conflict

**Decision.** When a reached capture of a rhei root no longer holds an
invocation record path an older reached capture of the same root held, or
holds, at a path no older capture held, a record whose `invocation_id` an
older capture held at another path, trace reports a `record_rewritten` gap
with the root as `subject`, as for a record held with other bytes
([§DF-held-record-is-not-rewritten](held-record-is-not-rewritten.md#df-held-record-is-not-rewritten-an-invocation-record-held-with-other-bytes-before-is-a-conflict-and-the-first-bytes-stay-its-rows)). Its `detail` names the path that is gone and
the record that held it, or the new path, the invocation and where it was
first held; its evidence is the capture and, for a new path, its object.
The root's model rows are then those of its newest capture before the first
that rewrote, moved or removed a record. [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish) [§FS-trace.6](../../../requirements.md#6-gap-codes)

**Why.** The write-once check compared bytes held at the same path, and rhei
names each record by a hash of the time, its process and a sequence number,
so a record removed and written again under another name was never compared
with what histor first held: its session, task or pricing could change, and
the next keep's rows answered from it with no gap. Renaming is one more
command than rewriting in place, open to anything that can write the plan's
`runtime/`. A capture of a root holds the root's whole tree, every file it
did not omit by a fixed rule, so a path it lacks is gone, not unread; and
rhei neither moves nor deletes an invocation record, nor reuses a name, so
a record gone from its path, or the same invocation held twice, is not
news either.

**Why both checks.** The record gone from its path catches a rename whether
or not the renamed record keeps its `invocation_id`, and a removal; the
invocation held again catches a copy that leaves the record in place, which
would otherwise count the invocation twice and credit the copy's session to
it. Neither alone covers both.

**Limits.** rhei's full `reset` removes a root's `runtime/`, so a root reset
after a keep held it is reported the same way: the invocations it ran
before the reset still answer for its work, and the answer says the
records are gone. Records of a rhei older than attempt-level invocation ids
could share an id between retries of one visit; one held before its sibling
was written reads as held again. A record no capture held before it was
rewritten is judged by its start record alone
([§DF-model-matches-its-start-record](model-matches-its-start-record.md#df-model-matches-its-start-record-an-invocation-record-whose-model-its-start-record-did-not-hand-is-a-gap)).

**Alternatives.** Keying the write-once identity by `invocation_id` alone
was rejected: a record removed and replaced by one naming another
invocation would then be no conflict at all. Ignoring removals was
rejected for the same reason: the replacement is indistinguishable from a
record rhei wrote later.
