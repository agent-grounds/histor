# DF-pr-json-names-its-target: a pull-request object is held only under the pull request it describes

**Decision (E2E r3).** Before keep holds a forge object for `pr:HOST/OWNER/REPO#N`,
it checks the object's own identity against the target: a `number` other than
N, or a `url` that is not `https://HOST/OWNER/REPO/pull/N` for an alias of the
target's repository, is refused with `identity_conflict`, exit 2, and nothing
is appended. A field the object lacks is not checked. [§FS-sources.6](../../../requirements.md#6-forge) item 3

| Case | Outcome |
|---|---|
| `keep pr:…#1 --from-json p1.json`, `p1.json` naming `#1` | Held. |
| `keep pr:…#1 --from-json p2.json`, `p2.json` naming `#2` | Refused: the object describes `#2`, not `#1`. |
| `url` names another repository the scope declares no alias of | Refused. |
| `url` differs from the alias only in case | Held: forge names ignore case. |
| An object with neither `number` nor `url` | Held, as before: a field it lacks is null. |

**Why.** A forge observation's facts are recorded under its target and are
permanent: the trace of `#1` would answer with `#2`'s title, head, merge
commit and landing, with no gap to show it, and the record cannot be taken
back. The object already names what it describes, so checking it costs one
comparison. The rule is the one histor applies elsewhere: an identity binds
once, and evidence that names a different identity is a conflict, not an
observation ([§DF-one-commit-per-review](one-commit-per-review.md#df-one-commit-per-review-a-review-id-names-one-commit)).
Requiring `number` would refuse files the spec has always accepted with
missing fields, so a field is checked only where present.

**Cost.** One comparison per kept pull request; no new option, error code or
row.
