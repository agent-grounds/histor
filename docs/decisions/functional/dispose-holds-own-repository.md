# DF-dispose-holds-own-repository: disposing a main checkout holds what only its git directory keeps

**Decision.** When the disposal boundary holds the repository's own git
directory, the main checkout rather than a linked worktree, that `.git` is
the worktree's repository, not a nested one, and the disposal holds every
commit git's own reachability still counts there that nothing else keeps:
each ref outside `refs/remotes/*` (tags, peeled to their commit, and
`refs/stash`), each worktree's HEAD and each reflog entry, less what a
remote-tracking ref, a custodian ref or a HEAD or local-branch tip already
held reaches. Those commits are held as `produced` revisions in the same
record, one git item for each of the fewest of them that reach the rest
(`git merge-base --independent`). A linked worktree's disposal is unchanged:
its repository survives the removal. [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** Deleting a main checkout deletes the repository, so a stash, an
unpushed tag or a commit only a reflog names was lost while the receipt said
held, and `--require-held` let the caller's check pass. Refusing the main
checkout as unknown ownership would contradict the nested-repository way out,
which is to dispose that repository on its own
([§DF-dispose-refuses-nested-repositories](dispose-refuses-nested-repositories.md#df-dispose-refuses-nested-repositories-a-disposal-refuses-a-nested-repository)),
and would leave a clone no custody at all. Following git, the commits kept are
exactly what `git gc` would keep (`rev-list --all --reflog` across worktrees),
and holding the fewest independent tips keeps the record small: a bundle of a
tip carries everything it reaches, and a repository with no stash, tag or
orphaned reflog entry adds no item, so a repeat stays a noop. The git
directory's other contents (config, hooks, the index) are git's own state, as
a linked worktree's administrative directory is, and are not held.
