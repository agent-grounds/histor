# DF-dispose-holds-head: a disposal holds the commits only HEAD or a local branch keeps

**Decision.** A disposal of a git worktree records HEAD's full oid as the
workspace item's `head`, the base its uncommitted files apply to. Every tip
among HEAD and the repository's local branches that no remote-tracking ref
(`refs/remotes/*`) and no custodian ref of the repository reaches is held as a
`produced` revision in the same record, one git item per tip; a tip a remote
or a custodian already keeps is not copied. A tip whose objects are missing
refuses the disposal. [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** A held receipt licenses `git worktree remove`, which takes the
worktree's HEAD and reflog with it: a detached commit, or a branch the caller
deletes next, was lost while the receipt said held, and the uncommitted files
had no recorded base to apply to. A local branch is one command from deletion,
so only a remote-tracking ref or a custodian's declared commitment
([§FS-revisions.4](../../../requirements.md#4-bundles)) counts as keeping a commit. Holding tips
rather than single commits follows git: a bundle of a tip carries everything
it reaches, and an already-held tip is no new observation, so a repeat
disposal stays a noop.
