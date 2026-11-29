# DF-dispose-omits-special-files: a disposal omits every special file in its boundary

**Decision.** A special file, a FIFO, socket or device, is never held: it has
no bytes a tree can hold and no git mode. Wherever a capture meets one, in a
rhei root or in a disposal boundary, it is an omission with reason
`special-file`. Git lists none, untracked or ignored, so a disposal of a git
worktree does not wait for git to name one: it searches the boundary's
directories, skipping `.git`, contained roots (whose own walk omits them
alike) and paths already omitted, and records each special file it meets, in
a tracked, untracked or ignored directory, as a `special-file` omission of
the record and the receipt. [§FS-objects.3](../../../requirements.md#3-omissions) [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** The caller checks the receipt against the inventory before the
removal: every path is held or omitted. A FIFO git does not list was neither,
so the check could not pass on an honest inventory, and the removal deleted
it without a trace, while the same FIFO in an ignored directory was omitted.
One reason for one kind of file, wherever it lies, keeps the receipt a
complete account. Holding nothing for it follows git, which keeps no special
file either; the search is a directory read, with no extra git call.
