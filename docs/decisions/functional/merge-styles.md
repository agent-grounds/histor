# DF-merge-styles: every commit a merged pull request landed lands it

**Decision (E2E-23).** Keeping a merged pull request computes its landing in
the first enrolled checkout of the repository its alias names, when that
checkout has the merge commit the forge reports, and records the style as
`merge_style` in the observation. `merge`: the merge commit has two parents,
and it lands with every commit behind its second parent and not its first.
`rebase`: the pull request's N commits (its head, not its base) match the N
first-parent commits ending at the merge commit by stable patch-id, in order,
and each of those lands. `squash` otherwise: the merge commit lands. Without
the pull request's commits in the checkout the style is `null`, as it is
without the checkout or the merge commit, and only the merge commit lands.
[§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles)

**Why.** A rebase merge reports one merge commit, the last rebased one, so a
line from any earlier rebased commit never reached the pull request or the
works its block names. The forge observed the landing; the checkout says what
it brought in. Patch-ids here are not a candidate pairing of an unobserved
commit with a work, which [§FS-coverage.3](../../../requirements.md#3-candidates)
keeps apart: they only tell a rebase from a squash among the merge commit's
own first-parent commits, and the whole ordered sequence must match. The
landing is computed in the keep, so trace still reads only held records and
the same question gives the same bytes. A style that cannot be told is
`null`, never guessed.

**Alternatives.** Landing the whole first-parent range back to the base oid
was rejected: the base oid moves with the base branch, and a range proves no
correspondence with the pull request's commits. Listing the rebased commits
as candidates was rejected: the merge commit is observed, so a candidate
would leave a landed line without its pull request. Asking the forge for its
commit list was rejected: a rebase merge's list names the pre-rebase commits,
which still need the checkout to pair.

**Amended: a rebase is read from its copies, and a squash is proven.** The
patch-id this rule paired by hashes a diff's context lines, so a rebase onto a
base that had moved beside the pull request's lines, or had already made its
change, read as a squash that landed the merge commit alone. A copy now keeps
its pair's author and message and makes its pair's change, judged without
context lines or by the paths it holds; a squash must make the whole change;
anything else is `null`. [§DF-rebase-copies](rebase-copies.md#df-rebase-copies-a-rebase-merge-is-read-from-its-copies-whatever-its-base-did)
