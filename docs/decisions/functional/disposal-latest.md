# DF-disposal-latest: a disposal restores as the worktree it was

**Decision.** A disposal is one observation of its whole boundary, so restore
counts it as one root when it decides whether a coherent latest exists,
together with every root it contains, wherever that root was observed (a root
kept on its own before the disposal is the same root), and
writes `workspace/latest/` as the worktree stood: the uncommitted files at the
top and each root the disposal contains at that root's path under the
boundary. A disposal that holds no file of its own, a worktree whose every
change was committed, is still that observation: its observation directory is
written empty, and as the latest it lays out an empty `workspace/latest/` with
its `workspaces` row, the commit and prefix it stood on. The capture's own
omissions, such as a rebuildable cache, appear in `manifest.json`'s
`omitted` list at their recovery-tree paths, under the observation and, for
the targets `workspace/latest/` lays out, under it too, never a session's
kept in the same record. `workspace/observations/` keeps
each tree as recorded, under the targets' encoded top-level directories, or a
fallback name where one is too long for a file name.
[§FS-restore.2](../../../requirements.md#2-layout) [§DF-restore-long-names](restore-long-names.md#df-restore-long-names-a-name-too-long-for-a-file-falls-back-to-a-cut-and-a-hash)

**Why.** The disposal's record already names its boundary, the roots it
contains and each root's path, all observed in one call, so composing them
claims no coherence the source lacked. A root kept before the disposal is a
root the disposal contains, so counting it apart would refuse the latest in the
usual sequence, keep the root then dispose its worktree. Refusing the latest left the most
common recovery, getting a deleted worktree back, without a readable answer.
A clean worktree is the commonest disposal of all, and counting only held
files as an observation left it with no `workspace/latest/` and a
`workspaces` row naming a directory the recovery tree did not hold.
The observation stays byte-for-byte the tree, so `workspace/latest/` is the
only composed view, and a reader can tell what was left out and why without
opening the vault.
