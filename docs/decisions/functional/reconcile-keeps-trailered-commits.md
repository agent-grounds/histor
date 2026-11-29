# DF-reconcile-keeps-trailered-commits: keep --all holds the commits that carry a work the scope holds

**Decision (R2-9).** `keep --all` holds, as `produced` revisions, the commits
of each declared checkout of an enrolled repository that `git log --all`
reaches and whose `Histor-Work:` trailer names a work some record of the scope
names. The trailer join then relates each to its work in the same append.
[§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)

**Why.** The logs-only flow is `begin`, the commit-msg hook, `keep --all` and
`trace`. The trailer joins only a held commit
([§DF-trailer-joins](trailer-joins.md#df-trailer-joins-a-held-commits-trailer-joins-it-to-its-work)), and nothing in that flow held one,
so a commit made under a binding traced `no_record`. The reconcile already
asks again for every held pull request that carries a work the scope holds
([§DF-reconcile-reasks-unmerged-prs](reconcile-reasks-unmerged-prs.md#df-reconcile-reasks-unmerged-prs-keep---all-asks-the-forge-again-for-each-held-pull-request-not-yet-merged)); the commits that
carry one are the same rule for the other carrier. The set is git's own walk
and the scope's own works, so a repeat over an unchanged repository is the
same record, and a commit made since is held by the next reconcile.

**Alternatives.** Keeping on `begin` exit was rejected: it covers only an
attached child, never a detached launch, and adds custody to a command that
binds. Naming an explicit `keep --repo DIR HEAD` step was rejected: it holds
only one tip and leaves every other commit of the flow unheld. Holding only
commits on no remote-tracking ref was rejected: a commit pushed before the
reconcile would then never be held.
