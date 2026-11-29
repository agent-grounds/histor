# DF-session-harness-is-the-family: a session is named by its harness family, not its agent slot

**Decision.** The `<harness>` of `session:<origin>/<harness>/<native-id>` is
the invocation record's `agent_family`; a record without one (written before
rhei recorded the family) falls back to its `agent`, which rhei resolves as
the family of a profile that declares none. The agent slot a family runs
under never appears in a session identifier. [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** `agent` is the rhei profile's own id, an account slot that changes
whenever slots change, while the scope's enrolled agents are praktor harness
names ([§FS-scope-file.2](../../../requirements.md#2-generic-defaults)). Naming a session by its slot made the
identifier unstable and made a keep or trace by the harness name refuse a
session the accounting does name. The family is rhei's own resolved harness,
so the fallback reads old records exactly as rhei does and changes nothing for
them.
