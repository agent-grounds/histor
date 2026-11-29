# DF-review-start-custody: reviewed code is held from the start of its review

**Decision (R2).** Revision A is held as `produced` before its reviewer runs.
The review is of the immutable commit A, and completion records `reviewed` for
A whatever `HEAD` has become. Before every direct rewrite the caller holds A,
B and the lease's OLD, and the rewritten C is kept with `--supersedes B` in one
append. [§FS-revisions.2](../../../requirements.md#2-the-review-sequence) [§FS-revisions.3](../../../requirements.md#3-rules) [§FS-keep.3](../../../requirements.md#3-roles-and-options)

| Case | Outcome |
|---|---|
| Interrupted review | A's bytes are held; the review supplies no approval. |
| `HEAD` drifted from A to B during review | The review is recorded for A, regardless of `HEAD`. |
| OLD equals B | OLD is still captured as `superseded`; objects deduplicate, so this adds one role assertion and no bytes. |
| The rebase changed nothing, so C equals B | C's keep declares no predecessor and the push goes on. [§DF-noop-rewrite-supersedes-nothing](noop-rewrite-supersedes-nothing.md#df-noop-rewrite-supersedes-nothing-a-rewrite-that-changed-nothing-declares-no-predecessor) |
| The successor capture fails | Nothing was published and the push stops; a lost response is recovered by a retry that returns the same receipt. |

**Why.** Holding A at the start closes the only window in which reviewed code
can be lost: the time between starting a review and finishing it. The other
outcomes follow git. A review is of a commit, the way `git show <oid>` is, and
never of whatever is checked out. A rewritten commit's predecessor belongs to
the capture itself, the way a commit carries its parent; a separate, optional
`link` call would leave the most common rewrite undeclared exactly when it
matters.

**Cost.** One option on `keep`, `--supersedes`, narrowed to one produced
revision and one predecessor in the same repository. [§DF-small-surface](small-surface.md#df-small-surface-the-smallest-option-set-plus-one)
