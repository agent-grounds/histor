# DF-unheld-is-reached: an unheld observation is reached through its target

**Decision.** A record with an item in status `unheld` is reached by a query
whose component holds that item's target, as a `loss` record is reached
through its lost targets. The pre-push hook under `warn` records such an
observation for a pushed-over head whose objects are missing, and a direct
`keep` under `warn` for a revision its repository lacks; trace of that head
answers `partial` with the revision's `observed_on` refs, the observation's
coverage row and, with no work, the gap `work_unknown`. No new gap code: the
coverage row already says what is missing and why.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-hook.2](../../../requirements.md#2-pre-push)

**Why.** The observation holds no tree and, without a bound work, no
relation, so the walk had no edge into it and the answer was `no_record`,
"histor knows nothing", about a head histor durably recorded as lost to it.
That contradicts [§DF-held-is-an-answer](held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer): the record is retained, so it is an answer.
Reaching it through the item's target reuses the rule loss already follows,
adds no state, and the same cut still gives the same bytes.
