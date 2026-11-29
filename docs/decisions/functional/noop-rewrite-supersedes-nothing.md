# DF-noop-rewrite-supersedes-nothing: a rewrite that changed nothing declares no predecessor

**Decision (E2E r3).** `keep git:C --as produced --supersedes git:B`, where B
resolves to C's own commit, is C's plain `produced` keep: it holds C, writes no
`superseded` item and no `supersedes` relation, and exits 0 (`noop` when C is
already held that way). A revision still never supersedes itself.
[§FS-keep.3](../../../requirements.md#3-roles-and-options) item 3 [§FS-revisions.3](../../../requirements.md#3-rules) item 5

| Case | Outcome |
|---|---|
| The rebase rewrote the branch, C differs from B | C and its predecessor B in one append, as before. |
| The branch was already on its base, C equals B | C's plain produced keep; the review sequence goes on to push. |
| B is spelled differently but resolves to C (`HEAD`, a short oid) | The same: the comparison is by resolved commit. |

**Why.** The review sequence keeps C with `--supersedes B` unconditionally and
stops the push when that keep fails ([§FS-revisions.2](../../../requirements.md#2-the-review-sequence)). Shipping a branch that is
already up to date is the common case, and `git rebase` then succeeds and
changes nothing; refusing the keep made the prescribed sequence fail exactly
there. The declaration "C replaces B" with C equal to B says no rewrite
happened, so recording nothing beyond C is the true record, and C is never
held as `superseded`. Asking every caller to guard the call with an oid
comparison would put the rule in each script instead of in one place.

**Cost.** None: no option, row or error code; one usage refusal fewer.
