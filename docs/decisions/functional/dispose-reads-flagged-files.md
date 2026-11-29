# DF-dispose-reads-flagged-files: a disposal reads the files git is told not to

**Decision.** A tracked file whose index entry carries the skip-worktree or
assume-unchanged bit is not taken as unchanged on git's word. For each such
entry that `git status` does not list (its index matches HEAD), the disposal
compares the file on disk with the index entry: its git mode, and its raw
bytes against the index blob. A file that differs, or a directory standing
where it was, is held like any modified file. An assume-unchanged file gone
from disk is recorded as a `deleted` path; a skip-worktree file absent from
disk lies outside a sparse checkout and is no deletion, since restoring
HEAD's bytes there loses nothing. An unchanged flagged file is not held.
[§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** Both bits tell git to skip reading the file, so `git status` and
`git diff` report nothing for it whatever the disk holds. The disposal is
custody before a deletion: an edit there is the only copy, and a receipt
that said held while dropping it would let the removal destroy it. Git still
decides what is authored, a tracked file, but the bits are a speed hint, not
a statement about the bytes. Comparing raw bytes, without filters, holds
exactly what the removal deletes; one `git ls-files` and one
`git cat-file --batch` call cover every flagged entry.
