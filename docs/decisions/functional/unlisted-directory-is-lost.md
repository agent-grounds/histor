# DF-unlisted-directory-is-lost: a directory whose entries cannot be listed is lost, never held empty

**Decision.** When a root's capture or a disposal meets a directory whose
entries it cannot list (no read or search permission, or a listing error), it
records that directory as lost under its own path, with code `io_failed` and
the error as detail: exactly as an unreadable file is lost. Without
`--allow-loss` the call refuses, exit 1, naming the directory, and appends
nothing; with it the item is `loss`, its `loss` rows list the directory, and
the path is in `omitted` with reason `loss`. The directory is never a
`directory` entry, and its files are not named, since they could not be read.
In a git worktree every directory of the boundary outside `.git`, contained
roots and ignored paths is listed for this, because git only warns about such
a directory; a tracked path under it, which git then reports deleted, is no
`deleted` row, and a tracked path that cannot be looked at for any reason but
absence is lost alone. The boundary's own directory is never lost: a boundary
that cannot be listed fails the call. [§FS-workspace.3](../../../requirements.md#3-loss) [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** Reading an unlistable directory as empty turned bytes it could not
see into a held empty directory: the receipt said held, and a caller that
trusted it removed the only copy. Losing the directory as one path is the
smallest honest answer: its contents cannot be named without reading it, and
per-file loss already says what the caller must decide on. Recording a
tracked file git could not stat as a deletion would describe a state the
worktree never had.
