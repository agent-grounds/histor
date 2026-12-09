# DF-model-matches-its-start-record: an invocation record whose model its start record did not hand is a gap

**Decision.** A keep of a rhei root compares each invocation record's
`model` with the model its own start record handed the agent, the agent
start record of the same `invocation_id`, `task_id` and `state`
([§DF-record-names-its-own-start-record](record-names-its-own-start-record.md#df-record-names-its-own-start-record-an-invocation-record-is-judged-by-its-own-start-record-and-one-that-names-none-or-anothers-is-a-gap)): the `model_name`, else the `model`, of the configuration
that start record stores, which histor holds, and failing that the value
after `--model` in its argument list. A record that disagrees adds the
reason `N of M invocation records name a model their start record did not
hand: P1, P2` to its root's `accounting` row, which is then a `gap`, and the
record counts in its model row under no model, `null`, which the PR block
prints `unknown`. A record with no held start record, or whose own start
record hands no model, is not judged; one whose start records are none of
them its own is a gap of its own, and so is one naming no `invocation_id`. [§FS-sources.5](../../../requirements.md#5-prompts) item 3

**Why.** The model rows and the PR block read the model from the invocation
records alone. Those records sit in the plan's `runtime/`, inside the
checkout an agent of a later state works in, so a yolo agent, a person or a
stray tool could rewrite `model` after the fact, and the next keep turned a
merged pull request's block into a claim that a model which never ran wrote
the code, with the trace `complete`. rhei resolves the agent once and writes
the start record, before the spawn, and the invocation record, after it, from
that one resolution, each once: the accounting record's `model` is the
resolution's handed model, the start record's configuration stores the same
resolution, and the argument list carries the model flag rhei built from it.
So a disagreement between the two is not a difference of opinion; it is a
record changed after rhei wrote it.

**Why the configuration first.** The stored configuration is rhei's own
resolution, held by digest, whatever the harness's flag is called. The
argument list is the fallback for a start record whose configuration histor
does not hold, and `--model` is the flag every harness histor locates takes.

**Why no model.** Both records sit where a later agent can write, so a
disagreement says one was changed, not which. Naming the start record's model
would trust the file an attacker who knew of the check would rewrite first;
naming the record's would print a model that may never have run. The row
still counts the invocation, its cost and its session, and the gap says why
its model is not named.

**Alternatives.** Comparing with the invocation id or the target slug, which
spell the model too, was rejected as the only check: they spell the profile
the agent ran under, not always the handed model name, so they would call an
honest record rewritten under a named model profile. Comparing with the
models the held transcript served is a check of its own ([§FS-sources.8](../../../requirements.md#8-served-models)): a
fallback model answers under the model rhei asked for, which is no rewrite.
