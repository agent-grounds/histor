# DF-pr-node: a pull request's node says when it merged and from which head

**Decision (E2E-81).** A pull request's trace node carries, beside `state`,
`base_ref`, `head_ref` and `merge_oid`, the head oid and the merge time its
observation recorded: `head_oid` and `merged_at`, `null` when the forge gave
none. `merged_at` is the forge's UTC timestamp as given. [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles)

**Why.** Someone asking what happened in a pull request asks when it merged
and from which head. Both facts are already held in the observation and its
item row; leaving them off the node made trace answer without them, and the
text trace without any time at all. They are facts of the same append, so
showing them reads nothing new and keeps the answer reproducible.

**Alternatives.** Adding every field of the item row (base oid, head
repository and owner, merge style) was rejected for now: the smallest node
that answers "when, and from which head" is these two, and the rest stays in
the held `pull.json`. Normalizing `merged_at` to another format was rejected:
the forge already gives an absolute UTC time, and rewriting it adds a rule
without a reader.
