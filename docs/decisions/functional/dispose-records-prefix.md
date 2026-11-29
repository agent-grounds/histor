# DF-dispose-records-prefix: a disposal records where its boundary sits in head

**Decision.** A disposal of a git worktree records on its workspace item, as
`prefix`, the boundary's directory in `head`'s tree, as `git rev-parse
--show-prefix` prints it: empty when the boundary is the worktree's top
level, else the directory ending in `/`; `prefix_b64` when it is not UTF-8,
and `null` outside git. The held files and the `deleted` rows stay relative
to the boundary, so the boundary as disposed is `head`'s tree at `prefix`
minus the deleted paths plus the held files. The prefix is part of the
item's identity and of the inventory the receipt is checked against.
Restore copies it into each `workspaces` row of `manifest.json` beside
`head`. [§FS-workspace.2](../../../requirements.md#2-disposal) [§FS-restore.2](../../../requirements.md#2-layout)

**Why.** A boundary below the worktree's top recorded its files and
deletions relative to itself while `head` names the whole commit, so
applying the manifest to that commit deleted the top's file of the same name
and kept the one that was really gone. Recording the deletions relative to
the repository instead would put the deletions and the exported files in
two frames, and the files cannot move: outside git there is no repository,
and contained roots already sit at their path under the boundary. One more
field names the base exactly, as git's own `<commit>:<prefix>` does, and
leaves every path in one frame.
