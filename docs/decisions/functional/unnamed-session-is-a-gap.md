# DF-unnamed-session-is-a-gap: an agent invocation that names no session is a gap

**Decision (H3).** An invocation record of a session-bearing harness
(`claude-code`, `codex`, `pi`; the record's `agent_family`, else its `agent`)
that names no `cli_session.id` is recorded, by a keep of its root with
sessions enrolled, as an invocation node
`rhei:<origin>/<root-id>/invocation/<record>`, `part-of` its root and run, with
an `accounting-transcripts` row in state `gap` whose subject is that
invocation. No finding is reported, so the receipt is unchanged.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-identifiers.1](../../../requirements.md#1-grammar)

**Why.** Accounting takes a session id from the line a harness writes when its
turn ends, so an attempt that was killed, timed out, hit a provider limit or
crashed leaves a record with no id. Such records are common, hundreds on one
workstation, and every one of them was silent: the session was never named,
so nothing was held and no row said so, and a root whose other sessions were
all held answered `complete` under a policy that requires
`accounting-transcripts`. The record is rhei's word that it ran an agent,
and the session's transcript is the evidence of what the agent did, so its
absence is a gap like a transcript that cannot be located ([§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate)).
Grading is per subject ([§DF-coverage-per-subject](coverage-per-subject.md#df-coverage-per-subject-coverage-is-graded-per-subject)), so the gap needs a
subject of its own; the invocation is that subject, and the record's file
name names it. The file name is unique within the root, always present and
free of reserved characters, while the record's `invocation_id` joins its
parts with `:`, which a selector would have to encode; the id is kept as an
attribute instead, beside the task and state, so the gap says which attempt
it was.

**Alternatives.** A `bytes_missing` finding, as for a session that cannot be
located, was rejected: the record never changes, so every later keep of the
root would answer with a null receipt for a session no keep can ever name. A
gap on the root or the run was rejected: it would merge every unnamed
attempt into one row and lose which one it was, and the root and run carry
other sources' rows. Recovering the id from the agent's log was rejected for
histor: decoding harness output is praktor's
([§FS-sources.4](../../../requirements.md#4-decoding-is-not-histors)), and rhei, which writes the record, is the
place that can name the session from the harness's first line. Treating
every harness as session-bearing was rejected: a program or an unknown agent
names no session by design, and a gap for it could never close. Telling
apart a record whose launcher refused before any harness started, by its
duration, its exit code or its log, was rejected: each is a guess or a
decoding of harness output, and such a record reads exactly as an attempt
killed in its first second. Its gap does not close; the one who knows no
session ran is the writer of the record, so the remedy is there: no agent
invocation recorded for a launcher that started no harness.
