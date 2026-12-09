# DF-unreadable-session-file-is-a-gap: a session file histor cannot read is a gap of its session

**Decision.** A file of a session's directory that cannot be read, such as a
subagent transcript its harness left unreadable, or a directory of it that
cannot be listed, is held nowhere and named in `omitted` with reason
`unreadable`. The session is held with every other file, its
`accounting-transcripts` row is a `gap` with reason `N of M files beside its
transcript cannot be read: P1, P2`, and the keep reports a `bytes_missing`
finding naming each path, so the receipt is `null`. This holds whether or not
the scope held the session before. The transcript itself that cannot be read
still refuses.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)
[§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) item 4

**Why.** The file was the session's `bytes_missing`, which a keep reports by
refusing. For a session the scope had never held, one unreadable subagent file
stopped every later reconciliation of the whole scope, the stuck scope
[§DF-held-session-source-may-vanish](held-session-source-may-vanish.md#df-held-session-source-may-vanish-a-held-sessions-vanished-transcript-blocks-nothing)
exists to avoid. For a session it had held, that rule dropped the failure, so
a subagent written after the first keep was missing from custody while the
older capture still read `present`: silently dropped. Holding the rest and
grading the session as a gap does neither. The newer capture's row replaces
the older one's
([§DF-newest-coverage](newest-coverage.md#df-newest-coverage-the-newest-observation-is-the-coverage)),
so every answer that reaches the session says what is missing, and the finding
keeps the receipt from vouching for it. A directory that cannot be listed hides
its files' names, so it is counted as one path. The transcript stays strict:
without it there is no session to hold.
