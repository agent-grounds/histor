# DF-git-layout: storage follows git's layout, and keeps erasable data in bodies

**Decision (D05).** Each element was chosen for git-likeness or for erasure.
[§FS-vault](../../../requirements.md#fs-vault-a-directory-readable-in-ten-years-without-histor) [§FS-objects](../../../requirements.md#fs-objects-exact-bytes-and-the-trees-that-list-them) [§FS-records](../../../requirements.md#fs-records-the-immutable-chain)

| Element | Decision |
|---|---|
| Pointer | A top-level `HEAD` holding `record:<64hex>\n`. `HEAD`, `objects/` and `records/` are authoritative; `refs/` and `index/` are derived. |
| Fanout | `objects/sha256/<2>/<62>.zst` and `records/sha256/<2>/<62>.json`, as git lays out `.git/objects`. |
| Tree | `{schema, entries}`: what is held, like a git tree. |
| Omissions | In the erasable event body, so a sensitive omitted path can be erased without losing the tree; a path is never both held and omitted. |
| Parent | A scalar `parent`, `null` at genesis: the v1 chain is linear. |
| Erasure header | `{targets, reason_code, authority_ref, intent}`; the free-text reason is an object referenced from the body. |
| Projection | `histor.trace.v1` with `projection: "1.0"`. |
| Hash check | `sha256sum` of a record file equals its name. DEL and every other non-control scalar stay literal. |
| Collection order | A total tie rule: canonical row bytes, with `null` before any value. |

[§FS-canonical-json](../../../requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes) [§FS-trace.5](../../../requirements.md#5-json)

**Why.** Git already answered most of these questions, and following it makes
the vault readable without histor. The two departures serve erasure: whatever
might have to be erased lives in a body object, so a record's hash never
changes when it is. jq is never a hash check because jq 1.7 rewrites DEL as
`\u007f`.
