# DF-work-landing-is-graded-through-its-heads: a copy that lands a work is graded on the reviews of that work's heads

**Decision (E2E round 3, extends DF-landed-copy-is-graded-through-its-head).**
Where `reviewed-code` is required, a revision that `lands` a work is covered
once that work has a head `part-of` it other than the revisions that land it
and a `reviewed-code` row covers every such head, as well as by a row for
itself. A squash made without a forge and declared by
`link git:SQ W --as lands` is therefore graded through the heads it copies:
`complete` when each of them is reviewed, `review_absent` with the copy as
subject when one is not.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-revisions.1](../../../requirements.md#1-roles) [§FS-restore.7](../../../requirements.md#7-the-recovery-check)

**Why.** With no forge there is no pull request whose `head_oid` names the
head a copy merged from, so the copy was graded only on its own rows. Before
the base branch was kept the copy was no head and the answer was `complete`;
the keep that holds it, which the recovery check asks for, made it a
`produced` head with no review, and the answer turned `partial` for good. A
copy that lands a work copies that work's code, and the `part-of` relations
already say which heads the work has. Requiring every one of them keeps
approval from moving forward: a work with an unreviewed head never covers its
copy. Reading relations the walk already retains adds no state, option or gap
code, and the same chain prefix still gives the same bytes.

**Alternatives.** Covering the copy through any one reviewed head of the work
was rejected: a second head of the work that no review covers would leave the
copy covered by another head's review. Leaving the copy out of the heads was rejected: it
would also drop the grade of a commit someone produced on the base branch.
Stating that the no-forge squash path never answers `complete` once the copy
is held was rejected: holding more bytes would make the answer worse.
