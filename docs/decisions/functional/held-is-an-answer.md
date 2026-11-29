# DF-held-is-an-answer: anything held is an answer

**Decision (D39).** A query that reaches a retained record, such as a held
rhei root, archive, revision or session, but no work answers `partial` with
the gap `work_unknown`, its subject the query. `no_record`, with the gap
`cause_unknown`, is kept for a query that reaches no retained record. A
native archive is reached through its `object:<sha256>/` tree directory, so
an object or record query shows the archive and its native-verify coverage.
A bare `--run` id names no node, so the run stays in the capture's item,
where `show` prints it.
[§FS-trace.2](../../../requirements.md#2-status-and-exit) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.10](../../../requirements.md#10-resolving-the-query)

**Why.** An old rhei root has no `begin`, so nothing binds it to a work. Its
trace listed every held artifact and still answered `no_record`, which reads
as "histor knows nothing" next to bytes it holds and can restore. Grading by
reached records instead of reached works makes the status say what the
answer shows, adds one gap code and no state, and gives the same bytes for
the same chain prefix. How an old root comes to have a work stays a separate
question; until it has one, the answer names the missing work as a gap.
