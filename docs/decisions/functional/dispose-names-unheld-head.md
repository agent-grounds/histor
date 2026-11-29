# DF-dispose-names-unheld-head: a disposal names a head it does not hold

**Decision (E2E r3).** A disposal names its `head` whether or not it holds
it. When a remote-tracking or custodian ref keeps the worktree's HEAD, the
disposal holds no revision for it, and the workspace item records as that
commit's `observed_on` `HEAD` and every ref whose commit it is, part of the
item's identity. Trace of the workspace or of the disposal's record lists the
commit as a revision node with those names, and a restore that reaches no
record holding it carries the commit's `code_unheld` gap. The receipt stays
`held` with no dependency row, and the named commit does not reach the
disposal. [§FS-workspace.2](../../../requirements.md#2-disposal) item 3 [§FS-restore.5](../../../requirements.md#5-missing-bytes)

**Why.** A worktree detached at `origin/main` with an edited file disposed as
`held` with nothing that named its base once the worktree was gone: trace of
the workspace listed the file and no commit, and a vault-only restore wrote a
manifest whose `workspaces` row named the head with `gaps` empty, so nothing
said that the files apply to a commit the vault does not hold, nor who keeps
it. The disposal already reads the refs for the tips it holds
([§DF-dispose-observes-refs](dispose-observes-refs.md#df-dispose-observes-refs-a-disposal-records-the-refs-each-held-tip-was-read-under)); reading them for the head it leaves to a
remote is the same read, and `refs/remotes/origin/main` on the node is the
custody. Restore already grades a commit a record only names
([§DF-restore-code-gaps](restore-code-gaps.md#df-restore-code-gaps-a-code-id-no-repo-holds-is-a-gap-that-never-refuses)), so naming the head is all the gap
needs.

**Alternatives.** A `held_dependent` workspace item with a dependency row
naming the remote-tracking ref was rejected: a dependency names a custodian,
whose declaration is a commitment to retain, and a remote-tracking ref or the
URL behind it is not one ([§FS-revisions.4](../../../requirements.md#4-bundles) item 2), so the row would
claim a promise nobody made and change what `--require-held` admits. Holding
the head anyway was rejected: a disposal leaves what a remote keeps to the
remote ([§DF-dispose-holds-head](dispose-holds-head.md#df-dispose-holds-head-a-disposal-holds-the-commits-only-head-or-a-local-branch-keeps)). Letting the named head reach
the disposal was rejected: the base may be any upstream commit, and trace of
it would then reach the disposal's work as if that work had produced it.
