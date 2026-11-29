# DF-secret-transcript-is-not-taken: a transcript that is a secrets file is never taken

**Decision.** A session transcript, located by `cli_session.store_path` or by
a locator, whose file name as named or as its symlinks resolve is a secrets
file ([§FS-privacy.3](../../../requirements.md#3-what-histor-never-takes)) is never read. `keep --all` records the session as an
`unheld` item, `part-of` its root, with an `accounting-transcripts` gap, and
lists its transcript path `<harness>/<file name>` among the record's
omissions with reason `secret`; the receipt is `null` and the call exits 0.
A single-target keep of the session refuses `custody_refused`, exit 1.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** The secrets rule named files by their whole name but was applied
only to the walks histor makes itself, a rhei root's and a disposal's. An
accounting record is a producer's file, so its `store_path` could lead
anywhere, `id_ed25519` included, and the key was held and served as a
transcript. Checking the resolved name as well closes the same path through
a symlink. The session stays an item, as an unlocated one does
([§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate)), so nothing is dropped silently;
the omission row says why in the vocabulary a root's own `.env` already
uses, and no `bytes_missing` finding claims the bytes are gone when they
were refused.
