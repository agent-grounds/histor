# DF-coverage-per-subject: coverage is graded per subject

**Decision (D40).** Trace grades each required source per subject. Every
subject that a reached row of the source names gets its own grade: only a row
of that source for that subject in state `present` or `not_applicable`
covers it, and an uncovered subject carries its own gap, with that subject as
the gap's subject. A required source that no row names is graded against the
work, as before.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-coverage.1](../../../requirements.md#1-coverage-states)

**Why.** A root whose accounting names two sessions, one held and one not,
answered `complete`: the held session's `present` row covered the source for
the whole answer, and the other session's `gap` row was listed but graded
nothing. A required byte that is missing must make the answer `partial`
whichever other subject happens to be held. Grading by the rows already
retained adds no state, gap code or option, and the same chain prefix still
gives the same bytes.
