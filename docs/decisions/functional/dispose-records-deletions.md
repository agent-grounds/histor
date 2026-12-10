# DF-dispose-records-deletions: a disposal records the tracked files the worktree deleted

**Decision.** A disposal of a git worktree records, on the workspace item, as
`deleted`, every path of HEAD under the boundary that the worktree no longer
has as a file, whether the deletion is staged or not: the paths `git diff
--diff-filter=D HEAD` lists that are absent from disk, are now a
directory or lie beneath a symbolic link. Each is a `{path}` row,
`{path_b64}` when it is not UTF-8, sorted by its bytes. The deletions are part of the workspace item's identity and of
the inventory the receipt is checked against, so a different set of deletions
is a new capture and a deletion during the call refuses with
`inventory_changed`. A path HEAD lacks is no deletion. Restore lists each
deleted path in `manifest.json` `omitted` with reason `deleted`, at the place
the file would have been exported. [§FS-workspace.2](../../../requirements.md#2-disposal) [§FS-restore.2](../../../requirements.md#2-layout)

**Why.** The held files and `head` alone describe a state the worktree never
had: a deleted tracked file comes back when the files are applied to HEAD,
and the receipt still said held. Recording deletions against `head` follows
git, which states a worktree as its HEAD plus a diff, and keeps the record
small: no whiteout object, no invented oid, only the paths.

**Why not through a link.** Git reads no path through a symbolic link: a
tracked `d/f` whose `d` became a link is deleted for git, and `d` is an
untracked link. Asking the disk through the link instead found `d/f` there,
so a directory moved to `e` and linked back as `d -> e` recorded no deletion
and held `d/f` as a file beside the link `d`: the disposed state applied to
`head` kept `d/f`, and restore, which cannot write a file beneath a link,
refused the disposal for good after the worktree was removed.
