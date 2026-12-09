# DF-whole-session: a session is held whole, its transcript and the directory beside it

**Decision.** A session is its transcript and, when one stands beside the
transcript's path, the directory named by the transcript's file name without
its extension, where a harness keeps the session's subagent transcripts and
offloaded tool results. Phase 1 holds the whole session: the transcript at
`<harness>/<file name>` and every regular file of that directory's tree at
`<harness>/<directory name>/<relative path>`, each a `transcript` entry. A
secrets file in the tree is a `secret` omission; a symlink or any other entry
that is neither a regular file nor a directory is a `special-file` omission,
and no link is followed. A symlink or special file standing where the
directory would is a `special-file` omission at `<harness>/<directory name>`
too, so a session directory a link replaces is named rather than passed over.
Such a link, and one at its `subagents/` directory or in that tree, also
makes the session's `accounting-transcripts` row a gap, since a subagent's
work may stand behind it
([§DF-subagent-is-part-of-its-session](subagent-is-part-of-its-session.md#df-subagent-is-part-of-its-session-a-subagents-transcript-is-held-as-part-of-its-session)).
An unreadable file in the tree is a gap of the session
([§DF-unreadable-session-file-is-a-gap](unreadable-session-file-is-a-gap.md#df-unreadable-session-file-is-a-gap-a-session-file-histor-cannot-read-is-a-gap-of-its-session)).
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** Only the transcript file was held, yet `accounting-transcripts` read
`present`. A Claude Code transcript refers to files under `<id>/` beside it,
`tool-results/` among them, so the held session was incomplete and nothing
said so: "present" must mean the session is complete. Holding the directory is
the smallest change that keeps the phase-1 promise of whole session blobs:
the name rule is the harness's own layout, needs no per-harness code or
declaration, and finds nothing for a harness that keeps no such directory.
The entries keep the transcript kind and its `<harness>` second component,
so restore exports each file under `transcripts/<harness>/` with its
original path, unchanged. Not following links keeps the held bytes those
the harness wrote in that tree, never a file a link reaches elsewhere.
