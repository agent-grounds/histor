# DF-carried-commit-is-graded-through-its-head: a commit a held bundle carries is graded on the review of that bundle's target

**Decision (E2E round 3, extends DF-heads-need-review).** Where
`reviewed-code` is required, a revision a held item's `carries` lists is
covered by a `reviewed-code` row for that item's target, as well as by one for
itself. An intermediate commit of a branch that `keep --all` holds as
`produced` is therefore graded through the head whose bundle carries it:
`complete` when that head's review is recorded, `review_absent` with the
commit as subject when it is not.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-revisions.1](../../../requirements.md#1-roles) [§FS-revisions.4](../../../requirements.md#4-bundles) [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** The reconcile holds every commit whose `Histor-Work:` trailer names a
held work, so each trailered commit of a multi-commit branch became a
`produced` head that needed a review of its own. A reviewed change answered
`complete` before `keep --all` and `partial` after it, and stayed `partial`
after it landed, which is the rule
[§DF-heads-need-review](heads-need-review.md#df-heads-need-review-every-produced-head-is-graded-on-its-own-review) rejected: requiring a review of every produced
revision. A review is of a commit ([§FS-revisions.1](../../../requirements.md#1-roles) item 3), and that
commit's code holds every change of the commits below it; the item's
`carries`, recorded at keep time, already says which they are. Reading it
adds no state, option or gap code, keeps trace off the repository, and the
same chain prefix still gives the same bytes. Approval still never moves
forward: a carried commit is covered by its descendant's review, never a
descendant by the review of a commit it carries.

**Alternatives.** Not keeping a trailered commit that a held bundle already
carries was rejected: the grade would depend on whether the reconcile ran
before or after the head was kept. Leaving carried commits out of the heads was
rejected: an unreviewed head's carried commits would then go ungraded with it
rather than each naming the review it lacks, and the rule would read the
produced rows of other records rather than the reviewed one. Bounding the cover
at a pull request's base was rejected: a review row names no base, and the
review is of the commit's whole code, not of a diff.
