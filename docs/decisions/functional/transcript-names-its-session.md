# DF-transcript-names-its-session: a transcript holds its session only when its bytes name the session

**Decision.** Before a located transcript is held as a session's, histor
searches its bytes for the session's native id, in chunks, decoding no line.
A file that holds no bytes, or whose bytes never name the id, holds none of
the session. The session is then `unheld`, as one no locator finds, with an
`accounting-transcripts` gap whose reason says which:
`its transcript is empty` or `its transcript never names its session id`. The
item names the path it found as `paths`, `keep --all` reports it with a
`bytes_missing` finding and a `null` receipt, and a single-target keep of the
session refuses `bytes_missing`, exit 1. A session the scope already holds
keeps its held capture while that capture still answers for it
([§DF-held-transcript-is-judged](held-transcript-is-judged.md#df-held-transcript-is-judged-a-held-capture-answers-for-a-session-only-while-its-bytes-are-the-sessions)), as when its transcript vanishes
([§DF-held-session-source-may-vanish](held-session-source-may-vanish.md#df-held-session-source-may-vanish-a-held-sessions-vanished-transcript-blocks-nothing)). A secrets file and a file that is not a regular
one are still never read ([§DF-secret-transcript-is-not-taken](secret-transcript-is-not-taken.md#df-secret-transcript-is-not-taken-a-transcript-that-is-a-secrets-file-is-never-taken),
[§DF-special-transcript-is-not-opened](special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened)).
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) item 4

**Why.** Holding checked only that the located file could be opened, so a
transcript cut to zero bytes before the keep, by a crash, a full disk or
another process, was held as the session: its artifact read `0` bytes and
`present`, its row `present`, and the pull request traced `complete` while
the vault held nothing of what the session did. The same check let any file
at the path stand for the session, so a file holding another session's
lines was held and graded as this one's, and its served models joined this
session's model row.

Every harness histor locates writes the session's id into the transcript: a
Claude Code line carries `sessionId`, a Codex rollout's session record its
`id`. So the id's absence is a fact about the bytes, not a parse of them, and
the search reads the file once, as the served-model read already does, while
decoding stays praktor's ([§FS-sources.4](../../../requirements.md#4-decoding-is-not-histors)).

**Alternatives.** Holding the bytes with a gap, as a session file beside the
transcript that cannot be read is held
([§DF-unreadable-session-file-is-a-gap](unreadable-session-file-is-a-gap.md#df-unreadable-session-file-is-a-gap-a-session-file-histor-cannot-read-is-a-gap-of-its-session)), was rejected: there the transcript
is the session's and only a file beside it is missing, while here the file
is not the session's at all, so holding it would put another session's
bytes, and its models, under this session's name. A size floor above zero
was rejected: no number of bytes says a file is a session's, while its id
does. A transcript cut short but still naming its id stays held, as the
newest bytes histor could read.
