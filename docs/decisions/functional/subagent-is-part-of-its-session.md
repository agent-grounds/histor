# DF-subagent-is-part-of-its-session: a subagent's transcript is held as part of its session

**Decision.** A Claude Code subagent's files, `agent-<id>.jsonl` and
`agent-<id>.meta.json` under the session's `subagents/` directory and a
workflow's under `subagents/workflows/<workflow>/`, are held as files of the
session that spawned them
([§DF-whole-session](whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it)),
never as child sessions `part-of` it. A subagent the session's directory
shows but histor does not hold makes the session's `accounting-transcripts`
row a gap: an `agent-<id>.meta.json` with no `agent-<id>.jsonl` beside it,
reason `N subagents without a transcript: agent-<id>`, and a link or special
file where its subagents would be kept, at `subagents/`, in its tree, or
where the session's directory would be, reason `N links or special files
where its subagents would be kept, not followed: <path>`. A transcript whose
turns ran a subagent while no directory stands beside it is no gap.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)
[§FS-sources.8](../../../requirements.md#8-served-models) item 6

**Why part of the session.** A subagent has no invocation record: rhei
started one harness process, its accounting names one session and prices it
whole, and the subagent ran inside that process. A child session would be a
node no accounting names, under a selector histor would have to invent from a
file name, with an `accounting-transcripts` row graded on nothing but that
file; it would read as a second session rhei never started. Held as files of
the session, a subagent is reached, graded, erased and restored with it, under
its original path, and the session's one row says whether all of it is held.
What a subagent adds that the session lacks is its model, and that is said in
the model rows
([§DF-served-models](served-models.md#df-served-models-a-model-row-names-the-model-that-served-it)),
not by a node of its own.

**Why a subagent the directory shows is a gap.** The harness writes a
subagent's `.meta.json` beside its transcript, so a meta file standing alone
proves a subagent ran whose transcript histor does not hold, from file names
alone, with no turn read
([§FS-sources.4](../../../requirements.md#4-decoding-is-not-histors)). On one
workstation about one in six of the meta files at the top of `subagents/`
had none. Graded `present`, such a session read as complete while that
subagent's work and the model that served it were in no answer, and for
attributing a pull request a false complete is the worst outcome: a gap says
what is missing, a false complete hides it. A
link or special file where subagents would be kept, the session's directory
itself included, is the same: histor never follows one
([§DF-whole-session](whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it)),
so whatever stands behind it is unread. Neither has bytes histor could fetch,
so neither reports a finding and the receipt stands, as for a session that
names no id
([§DF-unnamed-session-is-a-gap](unnamed-session-is-a-gap.md#df-unnamed-session-is-a-gap-an-agent-invocation-that-names-no-session-is-a-gap)).
The reasons are part of the session's inventory, because the files a session
held before this rule are the same bytes: without them its next keep would
repeat the `present` capture forever.

**Why no gap without the directory.** Proving a subagent's transcript missing
would need histor to read the turns that started it, which it does not do
([§FS-sources.4](../../../requirements.md#4-decoding-is-not-histors)), and even then the proof would fail: Claude Code
versions before the `subagents/` directory wrote a subagent's turns into the
session's own transcript, marked as a side chain, so a subagent with no file
of its own may be held already. A gap histor cannot prove would turn every
such session partial for nothing. Those inline turns still name the model that
served them, so a subagent's model is read either way.
