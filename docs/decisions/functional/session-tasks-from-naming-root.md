# DF-session-tasks-from-naming-root: a session takes its tasks from the root it is part-of

**Decision.** A keep of a rhei root records a session's `tasks` attribute
([§DF-session-names-its-tasks](session-names-its-tasks.md#df-session-names-its-tasks-a-session-names-the-tasks-it-ran-and-a-model-row-its-sessions-in-text)) only when the root holds the session's
naming record ([§DF-session-named-once](session-named-once.md#df-session-named-once-a-session-several-records-name-is-held-from-the-one-that-locates-it)), computed over the scope's roots in
`keep --all` order with a root outside them after them. Every keep of a root
applies it: `--all`, a single target, a disposal and `begin --keep-on-exit`.
Another root's records naming the same session record no `tasks` for it.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish) [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** Each root recorded the tasks its own records named, and trace kept
the attribute of whichever record it met last. A session two roots named was
`part-of` one root's run yet could list the other root's task, and which one
won changed from scope to scope with the order the records merged: the same
held sources gave different answers, and an answer could say a session ran a
task of a run it is not part of. The naming record already decides the
session's root and run, so letting it decide the tasks too adds no rule.

**Alternatives.** Listing every task of every record that names the session
was rejected: the root's body would carry facts read from another root's
bytes, or trace would need a merge rule for one attribute, and the answer
would still name tasks of runs the session is not `part-of`.
