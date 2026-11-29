# DF-landed-copy-is-graded-through-its-head: a landed copy is graded on the review of the head it merged from

**Decision (E2E round 2, extends DF-heads-need-review).** Where `reviewed-code`
is required, a revision that `lands` a pull request is covered by a
`reviewed-code` row for that pull request's `head_oid`, as well as by one for
itself. A rebase or squash copy that `keep --all` holds as `produced` is
therefore graded through the head its pull request merged from: `complete`
when that head's review is recorded, `review_absent` with the copy as subject
when it is not.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-revisions.1](../../../requirements.md#1-roles) [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** The reconcile holds every commit whose `Histor-Work:` trailer names a
held work, and a rebase or squash that copies the trailer gives the landed copy
one, so the copy became a produced head with no review of its own. A reviewed,
merged change answered `complete` before `keep --all` and `partial` after it,
and a squash commit without the trailer stayed `complete`: the grade depended
on whether the forge copied a trailer. The copy is the forge's landing of the
reviewed pull request, not new work by its producer, and the pull request node
already says which head it merged from ([§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 3). Reading
the `lands` relation and that attribute, both already retained, adds no state,
option or gap code, and the same chain prefix still gives the same bytes.

**Alternatives.** Leaving landed copies out of the heads was rejected: a pull
request merged at a head pushed after its review would then answer `complete`
through the predecessor's review. Not holding landed copies in `keep --all` was
rejected: the reconcile would leave a landed commit's bytes unheld. Stating
that landed code never answers `complete` under `reviewed-code` was rejected:
it would make every gate on a merged change fail.
