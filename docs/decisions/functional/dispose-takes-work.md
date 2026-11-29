# DF-dispose-takes-work: a disposal names its work by --work, never by its path

**Decision.** `keep --dispose DIR` takes `--work W`, with the meaning it has on
a target keep: the record's `work` array names W and every item of the
disposal, the workspace, each HEAD or local-branch tip it holds and each
contained root, is `part-of` W with basis `declared`. Without it the disposal
names no work, and trace never joins a bind's recorded worktree to a disposal
of the same path. [§FS-workspace.2](../../../requirements.md#2-disposal) [§FS-keep.3](../../../requirements.md#3-roles-and-options)

**Why.** The work begun in a worktree is the question a disposal is asked
after the worktree is gone, and without an association trace of the work
showed only its node and a workspace gap. Reusing `--work` adds no option and
no rule: the walk already reaches items by `part-of` relations
([§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)). Joining by the bind's worktree path instead would be implicit and
wrong for a path reused by a later worktree, as a root is its identity and not
its path ([§FS-begin.2](../../../requirements.md#2-which-work)); binding stays explicit, as at launch
([§DF-explicit-binding](explicit-binding.md#df-explicit-binding-a-work-is-bound-explicitly-at-each-covered-launch)).
