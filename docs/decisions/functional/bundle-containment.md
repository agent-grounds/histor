# DF-bundle-containment: a held bundle registers its blobs

**Decision.** A revision keep registers the containment of each bundle it
builds: one `details.contains` row `{container, member}` per distinct blob the
bundle carries, the container being the bundle's SHA-256 and the member the
SHA-256 of the blob's bytes, the hash a person computes from the committed
file. Erasing that hash takes every bundle carrying the blob whole, and a
later keep whose bundle still carries it is refused `erased`, exit 1.
[§FS-revisions.6](../../../requirements.md#6-constructing-a-bundle) item 4 [§FS-erase.4](../../../requirements.md#4-registered-containment)

| Case | Outcome |
|---|---|
| A secret committed at `HEAD`, `HEAD` kept, then `erase object:<sha256 of the file>` | The dry-run lists the blob and the bundle; the erasure withholds the bundle and verifies `ok`. |
| A descendant kept after the erasure, self-contained | Refused `erased`: its bundle carries the blob in its history. |
| A descendant kept thin, the blob only behind the custodian base | Held: the bundle does not carry the blob. |

**Why.** Bundles are opaque containers like archives, but no keep registered
what they carried, so erasing a committed secret by its hash was refused
`selector_invalid` with "no record of this scope references" it, which was
false, and the person had to find the bundle id by hand. Erasing the bundle
by its own id would leave the secret's hash untombstoned, and the next keep
would hold it again. Registering blobs reuses the closure, the dry-run, the
tombstone and the refusal archives already have, and adds no surface. Naming
the bundles in the refusal instead was the alternative; it keeps a second
path to the same erasure and still lets the bytes come back.

**Cost.** No new option, field or error code. A keep reads every blob its
bundle carries once, under the lock, and the record carries one row per blob,
so a self-contained bundle of a large history carries many rows. Records
appended before this rule are not backfilled. Trees, commits and tags are not
registered: a secret in a commit message is reached only by erasing the
bundle by its own id.
