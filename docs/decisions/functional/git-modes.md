# DF-git-modes: file modes follow git, and an empty directory is an entry

**Decision.** A held file's mode is git's: `100755` when the owner's execute
bit is set, otherwise `100644`, and a symlink is `120000`. No other permission bit
is kept. Restore writes a file as `git checkout` does, `0666` or `0777` under
the caller's umask, and every manifest file row carries the entry's `mode`,
so the normalization is stated rather than discovered. A directory the
capture walk finds empty is held as a `directory` entry (`040000`, object
`null`) and restored as an empty directory, in a disposal's worktree too,
where git lists no empty directory.
[§FS-objects.2](../../../requirements.md#2-trees) [§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps) [§FS-workspace.2](../../../requirements.md#2-disposal) [§FS-restore.2](../../../requirements.md#2-layout) [§FS-restore.3](../../../requirements.md#3-publication)

**Why.** Following git keeps the tree format the one git already reads, and
the recovery tree behaves as a checkout of it would. Writing a fixed `0644`
ignored the caller's umask, so an owner-only file came back readable by
others even where the caller had asked for owner-only files; under the umask
the caller's own policy decides. Keeping the full permission bits would add
a mode set no git tool knows for little gain, since ownership, ACLs and
timestamps are not kept either. An empty directory holds no bytes, but it is
part of a root's layout, and the tree already has an entry kind for it, so
holding it costs no new surface; dropping it silently was a loss nothing
recorded. A disposal cannot take its directories from `git status`, which
hides an empty one: the worktree's removal deletes it all the same, so the
disposal asks `git ls-files --others --directory`, which names it.
