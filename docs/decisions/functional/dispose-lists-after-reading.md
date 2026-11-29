# DF-dispose-lists-after-reading: a disposal lists its boundary after its last read

**Decision.** The check a disposal makes before its receipt, under the lock
and after staging, has two passes. It first inventories the boundary and
reads every source file's bytes again, comparing paths, modes, deletions,
`head`, held tips and bytes with what was staged. It then lists the boundary
once more without reading bytes, and compares paths, modes, deletions, `head`
and held tips again, and each source file's lstat (size, modification and
change times, device and inode) with the lstat taken just before its bytes
were read in the first pass. Any difference refuses with `inventory_changed`,
exit 1, and nothing is appended. A path that appears in the boundary is a
changed path. A file whose lstat moved after its last read counts as changed
even if its bytes did not, since telling the two apart would mean reading it
a third time. The detail names the first changed entry in sorted order and
how it changed (`bytes`, `mode`, `written`, `appeared`, `vanished`, or what
`HEAD` was and is), so the operator can find the writer that was not
excluded. [§FS-workspace.2](../../../requirements.md#2-disposal) item 2

**Why.** A single inventory lists the paths first and reads the bytes after.
For a large boundary the read takes seconds, and a path that appeared, or a
file already read that was written, during that time was not seen: the
receipt said `held` while the boundary held a file the record does not. That
leaves an unheld window. Listing after the last read shrinks the window to
the time between that listing and the record write. Comparing stat data
rather than reading the bytes again follows git, which uses stat data to
tell whether a file in the work tree changed since it was last read.
