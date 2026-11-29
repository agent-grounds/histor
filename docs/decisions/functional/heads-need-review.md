# DF-heads-need-review: every produced head is graded on its own review

**Decision (E2E round 1, extends D40).** Where a work's policy requires
`reviewed-code`, every head is one of its subjects: a revision a
`produced-code` row names and no `superseded-code` row names. A head no
`reviewed-code` row names gets a coverage row in state `gap` and the gap
`review_absent`, each with the head as subject, so the answer is `partial`
until a review of that head is recorded.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-revisions.1](../../../requirements.md#1-roles)

**Why.** The ship sequence reviews A, then keeps C as produced superseding A.
Per-subject grading only graded the subjects review rows named, so the
trace of C graded A's review and answered `complete`, and a gate on
`trace --require-complete` passed an unreviewed head. The design says the
review of the shipped head is absent unless separately recorded, and approval
of A never transfers to C. Reading the produced and superseded rows the walk
already retains adds no state, option or gap code, and the same chain prefix
still gives the same bytes.

**Alternatives.** Requiring a review of every produced revision was rejected:
a rebase would leave its replaced commit `partial` forever, though it never
shipped. Walking git ancestry to accept a review of a descendant was
rejected: trace reads retained records, not the repository.
