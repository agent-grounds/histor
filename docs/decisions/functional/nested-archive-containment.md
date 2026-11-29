# DF-nested-archive-containment: a tar inside a kept tar registers its members

**Decision.** An archive keep registers containment for every tar it can read
inside the held tar, at any depth: a member whose bytes read as a tar is a
container of its own regular-file members, with one `details.contains` row
`{container, member}` each, the container being that member's SHA-256. The
closure is transitive, so erasing a nested member takes the inner tar and the
held outer tar whole. A member that does not read as a tar, compressed or
not, is only bytes. [§FS-keep.6](../../../requirements.md#6-native-archives) item 5 [§FS-erase.4](../../../requirements.md#4-registered-containment)

| Case | Outcome |
|---|---|
| `outer.tar` holds `inner.tar`, which holds `t.txt` | Rows `{outer, inner}` and `{inner, t}`; erasing `t` withholds `inner` and `outer`. |
| A tar kept after `t` is erased, with `t` inside a nested tar | Refused `erased`, exit 1. |
| A member that is a gzip of a tar | One row for the gzip's bytes; nothing inside it is listed. |

**Why.** With only direct members registered, a secret one tar deeper was
outside the closure: the erasure completed, `verify` was `ok`, and the held
outer tar still served the secret. Rows that name the inner tar as the
container, rather than flattening every member onto the held tar, keep the
inner tar's own hash in the closure, so any other record holding those bytes
is withheld too.

**Cost.** No new option, field or error code; more rows for nested archives.
Histor reads tar framing only, as it already does for the held tar; it does
not decompress, so a secret inside a compressed member is reached only by
that member's own hash.
