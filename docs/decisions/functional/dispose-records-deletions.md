# DF-dispose-records-deletions: a disposal records the tracked files the worktree deleted

**Decision.** A disposal of a git worktree records, on the workspace item, as
`deleted`, every path of HEAD under the boundary that the worktree no longer
has as a file, whether the deletion is staged or not: the paths `git diff
--diff-filter=D HEAD` lists that are absent from disk or are now a
directory. Each is a `{path}` row, `{path_b64}` when it is not UTF-8, sorted
by its bytes. The deletions are part of the workspace item's identity and of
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
