# DF-special-transcript-is-not-opened: a transcript that is not a regular file is never opened

**Decision.** A session transcript named by `cli_session.store_path` that,
as its symlinks resolve, is not a regular file (a directory, a FIFO, a
socket or a device) is never opened. `keep --all` records the session as an
`unheld` item, `part-of` its root, with an `accounting-transcripts` gap, and
lists its transcript path `<harness>/<file name>` among the record's
omissions with reason `special-file`; the receipt is `null`, the root is
kept, and the call exits 0. A single-target keep of the session refuses
`custody_refused`, exit 1, naming the session and the path.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** A producer's `store_path` can lead anywhere. Opened as a
transcript, a FIFO blocks `keep --all` forever, a directory aborts it with a
bare read error naming nothing, and `/dev/null` is held as an empty
transcript graded `present`. The session's own tree already omits such an
entry as `special-file`, never followed
([§DF-whole-session](whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it)); the transcript gets the same rule
and the shape a secrets transcript has
([§DF-secret-transcript-is-not-taken](secret-transcript-is-not-taken.md#df-secret-transcript-is-not-taken-a-transcript-that-is-a-secrets-file-is-never-taken)), so nothing is dropped
silently and no `bytes_missing` finding claims bytes that never existed.
Locators already match regular files only.
