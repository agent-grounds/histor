# DF-held-transcript-is-judged: a held capture answers for a session only while its bytes are the session's

**Decision.** A session the scope already holds keeps its held capture when
a keep cannot hold its transcript now
([§DF-held-session-source-may-vanish](held-session-source-may-vanish.md#df-held-session-source-may-vanish-a-held-sessions-vanished-transcript-blocks-nothing)) only while the transcript its newest held
capture holds still answers for it:

- never when that transcript is the empty object, or an erased one;
- never when the session's files are now ambiguous, or outside the store
  or project directory its start record names: the bytes held before do
  not say which file is the session's now, and a session that went on in a
  file histor can no longer choose is not answered for by its old prefix;
- when its file is now empty or names another session, only when the held
  bytes name the session's id;
- when no locator finds its file any more, as before.

Otherwise `--all` records it `unheld`, with the reason and a
`bytes_missing` finding, as a session the scope never held. A named
transcript that cannot be read still refuses nothing for a held session:
refusing would leave the scope stuck, every later keep exiting 1 and
appending nothing, which is why a held session's source may vanish at all.
Trace, for its part, grades each
`present` `accounting-transcripts` row of a session whose newest reached
capture holds its transcript as no bytes a `gap`, reason `its transcript is
empty`, whatever that capture said. [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) item 4 [§FS-trace.9](../../../requirements.md#9-answer-computation) item 6

**Why.** Keep dropped every unheld outcome of a session any earlier capture
held, and since the transcript checks came in, those outcomes include a
file that is empty, never names the session, is ambiguous or lies where the
start record rules it out. Trace never looks at held bytes again, so a vault
in which an earlier histor held a zero-byte or wrong copy stayed `complete`
for good: the next keep found the file empty and, because the session was
held, said nothing. And a held session that went on growing stopped being
kept the moment a diverged copy appeared beside it, with no finding, its
old prefix graded `present`. A vanished transcript was let stand because
the held bytes were the session's; a held capture that is not the
session's, or that cannot be told from another copy, has no such claim.

**Why trace too.** A keep's findings do not reach an answer read later, and
a transcript cut between the check of its bytes and the hold under the
lock is held as no bytes by that very keep. An entry's size is in its tree,
so trace grades a held empty transcript without reading an object, and the
answer says it whichever keeps ran since.

**Limits.** A held transcript whose bytes name another session, held by a
histor before [§DF-transcript-names-its-session](transcript-names-its-session.md#df-transcript-names-its-session-a-transcript-holds-its-session-only-when-its-bytes-name-the-session) and whose file has since vanished,
still stands: the keep reads held bytes only when the file still stands
there, and trace reads none.

**Alternatives.** Never dropping any unheld outcome of a held session was
rejected: a transcript its harness cleaned up, or a file emptied after a
sound hold, would turn every later answer partial although histor holds the
session's bytes.
