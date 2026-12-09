# DF-sessions-located-by-id: a session without a transcript path is located by its native id

**Decision (D41).** An accounting-named session whose invocation record
carries no `cli_session.store_path` is located through the scope's session
locators for its harness, `[agents.<harness>] locators`: each pattern has
`{id}` replaced by the native session id and expands like a plan-root
pattern, and each regular file it finds is a candidate for the transcript,
which is chosen among them by their bytes and the session's start record
([§DF-transcript-chosen-by-its-start-record](transcript-chosen-by-its-start-record.md#df-transcript-chosen-by-its-start-record-among-copies-of-a-transcript-the-sessions-own-is-held-or-none)), never by order alone. `init` writes the locators of the harness stores it knows when
rhei is enrolled (`claude-code` and `codex`, under `HOME`). A session no
locator finds stays the unheld item of [§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate).
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-scope-file.3](../../../requirements.md#3-keys)

**Why.** rhei records the native session id but never the transcript's path,
so with real accounting no accounting-named session was ever held and the
rhei-only promise of [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish) was empty. The harness, not rhei, decides
where a transcript lives, so the scope declares it once per harness, the way
it declares plan roots, instead of histor guessing at capture time. The
declaration sits in the scope file and so in every observation's policy
object, and the held part records the path it read, so an answer still shows
where its bytes came from. Only the file named by an accounting-named id is
read, so a broad pattern (`.claude*` covers every account directory) takes
nothing the accounting does not name. A native id that could escape the
pattern or widen it matches nothing.
