# DF-one-commit-per-review: a review id names one commit

**Decision (D42).** The first keep that binds a review id with `--review`
fixes the commit it reviews. A later keep, or a second target in the same
call, that binds the same id to a different commit is refused with
`identity_conflict`, exit 2, and appends nothing. Repeating the same binding
is accepted. [§FS-revisions.1](../../../requirements.md#1-roles) [§FS-keep.3](../../../requirements.md#3-roles-and-options)

| Case | Outcome |
|---|---|
| `keep git:A --as reviewed --review R`, then the same again | The second call is a repeat; nothing conflicts. |
| `keep HEAD --as reviewed --review R` after `HEAD` drifted from A to B | Refused: R already reviews A. |
| `keep git:A git:B --as reviewed --review R` | Refused: one call cannot bind R to two commits. |
| A fresh review of B | Takes a fresh review id. |

**Why.** A review is of a commit, never of whatever `HEAD` is. [§DF-review-start-custody](review-start-custody.md#df-review-start-custody-reviewed-code-is-held-from-the-start-of-its-review)
Accepting a second commit under the same id would let trace report that a
review saw code it never saw, with no gap to show it. Refusing follows the
rule histor already applies to a root bound to a different work: an identity
binds once. Flagging the drift after the fact would need a new gap kind and
still keep a false row.

**Cost.** One read of the chain on a keep that carries `--review`; no new
option, error code or row.
