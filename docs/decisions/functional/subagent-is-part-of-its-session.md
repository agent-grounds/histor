# DF-subagent-is-part-of-its-session: a subagent's transcript is held as part of its session

**Decision.** A Claude Code subagent's files, `agent-<id>.jsonl` and
`agent-<id>.meta.json` under the session's `subagents/` directory and a
workflow's under `subagents/workflows/<workflow>/`, are held as files of the
session that spawned them
([§DF-whole-session](whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it)),
never as child sessions `part-of` it. A transcript whose turns ran a subagent
while no directory stands beside it is no gap.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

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

**Why no gap without the directory.** Proving a subagent's transcript missing
would need histor to read the turns that started it, which it does not do
([§FS-sources.4](../../../requirements.md#4-decoding-is-not-histors)), and even then the proof would fail: Claude Code
versions before the `subagents/` directory wrote a subagent's turns into the
session's own transcript, marked as a side chain, so a subagent with no file
of its own may be held already. A gap histor cannot prove would turn every
such session partial for nothing. Those inline turns still name the model that
served them, so a subagent's model is read either way.
