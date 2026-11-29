# DF-erase-crash-leftover: erase removes the bytes a crash left behind

**Decision.** An object whose bytes are in `objects/` though no record names
it, the leftover of an append killed between staging and `HEAD`, is held by
the vault, so erase accepts its id. Its closure is the object alone, its blast
radius and works are empty, and the erasure runs as any other: an intent that
withholds it, the deletion with fsync, the completion, and a tombstone that
refuses its return. An id the vault neither holds, references nor registers is
still `selector_invalid`. Reindex and later appends leave `objects/` alone.
[§FS-erase.1](../../../requirements.md#1-arguments) [§FS-append.1](../../../requirements.md#1-order)

**Why.** A keep killed after its objects were renamed into `objects/` leaves
them behind with no record, and verify lists them as `unreferenced_object`.
When one of them is a secret, the owner had no verb that could remove it:
erase reached bytes only through a record, and reindex never touches
`objects/`. Erase is already the one verb that deletes bytes and leaves an
audited tombstone, so extending its domain to every byte the vault holds adds
no verb, no flag and no collection pass. Collecting unreferenced objects at
each append would mean listing `objects/` on every keep, and doing it in
reindex would make a rebuild of derived state destructive; both remove a
secret without the tombstone that keeps a later keep from staging it again.
Leftovers that are not secrets stay as informational findings, which cost
disk and change no answer.
