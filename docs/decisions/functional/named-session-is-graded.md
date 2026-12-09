# DF-named-session-is-graded: a session an invocation record names is graded whether or not a capture holds it

**Decision.** The trace grades every session a held invocation record names,
not only the sessions some capture holds or reports. Each session an
`invocation` model row of the answer lists in its `transcripts` that no
`accounting-transcripts` row names adds such a row in state `gap`, reason
`no retained capture holds its transcript`, with the session as subject and
the model row's evidence. A work that requires `accounting-transcripts` is
then `partial`, with a `missing_required` gap naming the session.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 6

**Why.** A session's row was written only by a keep that took the session:
`keep --all` recorded one it could not locate as an `unheld` item with a gap,
while the keeps a run makes on its own, the root kept with `--work` and each
session kept alone, left nothing behind for a session they could not hold.
The single-target keep refuses and appends nothing, and the root's keep
records only the root. Grading then read only the rows that existed, so one
held sibling's `present` row covered the work, and a merged pull request
traced `complete`, exit 0, while the accounting it held named a session whose
transcript histor had never held. The next hourly `keep --all` turned the same
answer `partial`: holding more made the grade worse, and which keeps ran
decided what histor said.

The accounting is already held, and its model rows already list each session
they name. Grading from those rows makes the answer a function of what the
vault holds, never of which call came last: a session is graded the moment a
held record names it.

**Alternatives.** Making `keep <root>` record an unheld item for every named
session it does not hold was rejected as the only fix: it would still leave the
answer to depend on that keep having run after the session's own keep failed,
and a root kept before rhei wrote the session's record would not have it. It
would also duplicate, in every root capture, what the session's own keep
reports. A row from `keep --all` still stands where it exists, so a session
it reported unheld keeps its own reason.
