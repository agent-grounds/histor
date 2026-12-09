# DF-transcript-chosen-by-its-start-record: among copies of a transcript, the session's own is held, or none

**Decision.** When the locators find several files that name a session's id,
histor chooses among them instead of taking the first in byte order:

- Copies with the same bytes, or each a prefix of the longest, are one
  transcript, and the longest is held.
- Copies that diverged are narrowed by the start record of the invocation
  that names the session: to those under the store directory its argument
  list sets as an `env` assignment (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`), and
  for Claude Code to those in the project directory of the directory it
  started in. If those are one transcript, it is held.
- Otherwise the session is `unheld`, its `accounting-transcripts` gap reason
  `its transcript is ambiguous: …`, its item naming every file that names it,
  and a single-target keep of it refuses `bytes_missing`.

A file that does not name the id is no candidate at all
([§DF-transcript-names-its-session](transcript-names-its-session.md#df-transcript-names-its-session-a-transcript-holds-its-session-only-when-its-bytes-name-the-session)). A single candidate is
held unless its start record rules it out
([§DF-transcript-inside-its-start-record](transcript-inside-its-start-record.md#df-transcript-inside-its-start-record-a-transcript-its-start-record-rules-out-is-none-of-the-sessions)). [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-scope-file.3](../../../requirements.md#3-keys) item 4

**Why.** The default locator spans every account directory,
`~/.claude*/projects/*/<id>.jsonl`, and took the first match in byte order.
`~/.claude/` sorts before `~/.claude1/`, and `~/.claude1.bak/` before
`~/.claude1/`, so a backup, a migrated account or a stray copy anywhere in
that space shadowed the transcript the agent wrote: histor held a one-line
stale copy as the session, graded it `present`, and the pull request traced
`complete` with bytes the agent never finished. The real transcript was held
nowhere, and nothing said there was a choice.

The start record holds what decides it. rhei writes it before the agent
spawns, with the argument list it handed the OS and the directory it started
in, and Claude Code keeps a session under its store's `projects/` in a
directory named after that directory. Where a launcher picks the store at
exec time, as this machine's account slot launcher does, the argument list
names no store, and the project directory is all the record says.

**Why the longest of prefix copies.** On a machine that moves sessions
between accounts, the same session id stands in several account directories
with the same project directory, each copy a prefix of the newest: the
harness copied the transcript when the session moved and went on writing it
in one place. Calling those ambiguous would leave every moved session
unheld although one file holds every byte any copy does, and the start record
of the session's first invocation would pick the copy its later invocations
left behind. The longest copy is the transcript of every invocation that
wrote to it. Bytes that diverged are another matter: no copy holds the
other's, so histor holds the one the start record names, or none.

**Alternatives.** Holding every candidate under the session was rejected: the
answer would hold bytes that are not the session's as its transcript and read
their served models. Taking the newest by modification time was rejected: a
copy made later is newer, and a time says nothing about whose bytes they are.
Requiring the start record to name a single candidate even when only one
exists was rejected: a launcher that picks its store at exec time, or a
harness that keeps sessions somewhere the record does not say, would leave
every session unheld for want of a choice that was never needed.
