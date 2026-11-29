# DF-session-part-of-every-naming-root: every root that names a session relates it

**Decision.** A keep of a rhei root, when sessions are enrolled, relates
each session its invocation records name whose naming record
([§DF-session-named-once](session-named-once.md#df-session-named-once-a-session-several-records-name-is-held-from-the-one-that-locates-it)) another root holds: the session is
`part-of` this root, `recorded`, with this root's first record naming it as
evidence. The session stays held
once, from its naming record, which alone gives its run, its `tasks`
([§DF-session-tasks-from-naming-root](session-tasks-from-naming-root.md#df-session-tasks-from-naming-root-a-session-takes-its-tasks-from-the-root-it-is-part-of)) and its `accounting-transcripts` row.
Every keep of a root applies it: `--all`, a single target, a disposal and
`begin --keep-on-exit`. Through the relation a trace of that root, or of a
work bound to it, reaches the session and grades it with the naming root's
row; as for any shared entity, the walk joins the naming root into that
answer ([§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 1).
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** Only the naming root related the session, so another root's
answers never reached it: a work bound to that root listed a model row
naming the session in `transcripts`, but no session node and no grading of
its transcript, only a work-level `accounting-transcripts` gap. The same
session was graded from one root and invisible from the other. The relation
is a fact the root's own record states, so it adds no rule to the walk.

**Alternatives.** Relating the session to the other root's run as well was
rejected: the session would be `part-of` a run whose task its `tasks` do not
list, and the run's model row already names it. Reaching sessions from a
model row's `transcripts` in trace was rejected: the walk would gain a second
way to grow besides relations.
