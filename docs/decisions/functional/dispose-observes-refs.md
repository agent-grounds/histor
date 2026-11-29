# DF-dispose-observes-refs: a disposal records the refs each held tip was read under

**Decision (E2E r2).** Each revision a disposal holds records, as its
`observed_on`, `HEAD` when it is the disposed worktree's HEAD and every ref
whose commit it is, as `git for-each-ref` names it (`refs/heads/w`, a tag's
`refs/tags/v1` peeled to its commit, `refs/stash`). An attached HEAD thus reads
`HEAD, refs/heads/w`, a detached one `HEAD` alone. A commit held only through
a reflog entry or another worktree's HEAD records no name. The names are part
of the item's identity, as every `observed_on` is.
[§FS-workspace.2](../../../requirements.md#2-disposal) item 3 [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 2

**Why.** A disposal holds HEAD and the local-branch tips because the removal
that follows takes HEAD, and often the branch, with it. Before this, trace of
the workspace showed bare revision nodes: nothing said which one the files and
deleted paths apply to, nor which branch each was, and once the worktree and
the branch were gone the branch name existed nowhere in the vault. The names
are read in the same inventory that chose the tips, so recording them is a
fact of the keep with no later read of a repository that may have moved, the
same reasoning as [§DF-observed-refs](observed-refs.md#df-observed-refs-a-revision-records-the-refs-it-was-observed-under). `HEAD` is the name git itself gives the
detached case, and it marks the attached case too, so the base the workspace
item's `head` names is visible on its node without a new relation.

**Alternatives.** A relation from the workspace to its head revision was
rejected: `head` is already in the item, a relation type would be new surface,
and the branch names would still be missing. Recording only the refs under
`refs/heads/` was rejected for a main checkout, whose disposal holds what tags
and the stash keep: the ref is how a reader recognizes those commits.
