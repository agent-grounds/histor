# DF-corrupt-is-not-missing: a corrupt object is named as corruption

**Decision (E2E r1).** An object file that is there but fails its check (its
bytes do not hash to the id, or it is not exactly one plain zstd frame) is
`corrupt`, never `missing`. Trace grades its artifact `corrupt` and leaves an
`object_mismatch` gap with detail `the bytes do not hash to the id`; restore
refuses with `object_mismatch`, exit 1, and publishes nothing, or with
`--allow-partial` lists that gap in `manifest.json` and names the object in an
`object_mismatch` finding of its result (E2E r2). A keep that repeats the observation and so
stages bytes hashing to that id publishes them in place of a missing or
corrupt copy before it reuses the receipt; a sound copy is left alone and
erased bytes are never re-imported.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-restore.5](../../../requirements.md#5-missing-bytes) [§FS-append.3](../../../requirements.md#3-idempotency)

**Why.** Keep, show and verify already call a file that fails its check
`object_mismatch`; restore and trace calling the same file "missing" sent the
person looking for a deletion instead of tampering. One word everywhere is the
smaller surface. The repair follows git, which writes a loose object again
when it holds no sound copy: the id names the bytes, so bytes that hash to it
are the object and nothing about the record changes, and the receipt the
repeat reuses is then fully held again.
