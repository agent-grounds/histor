# DF-relative-store-path-names-none: a relative transcript path names no transcript

**Decision.** Only an absolute `cli_session.store_path` names a session's
transcript. An invocation record whose `store_path` is relative names no
transcript path: histor never joins it to the working directory, the root, the
record's directory or any other base. The session is located through the
scope's locators by its native id, as for a record naming none
([§DF-sessions-located-by-id](sessions-located-by-id.md#df-sessions-located-by-id-a-session-without-a-transcript-path-is-located-by-its-native-id)), and when no locator finds it, it is the unheld
item of [§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate). A record with a relative path does
not count as carrying one for [§DF-session-named-once](session-named-once.md#df-session-named-once-a-session-several-records-name-is-held-from-the-one-that-locates-it).
[§FS-sources.2](../../../requirements.md#2-joining) [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** A relative path was opened against the caller's current directory,
so `keep --all` from two directories held two different files as the same
session's transcript, and from a third refused the whole reconciliation. That
broke the first criterion: the same question gave different bytes depending
on where it was asked, and joined a source by working directory, which
[§FS-sources.2](../../../requirements.md#2-joining) forbids. Resolving against the root or the record's directory
would invent a base rhei never declares. Treating a relative path as none reuses the existing
locator fallback and its report, so nothing new appears in the surface.
