# DF-restore-long-names: a name too long for a file falls back to a cut and a hash

**Decision.** An observation's directory in a recovery tree keeps its
target's encoded top-level directory as its name while that name fits 255
bytes. Past 255 it is named by the first 221 bytes of the encoded name, cut
back to a whole character outside any escape, then `%~`, then the first 32
hex digits of the SHA-256 of the target. The disposal's `workspaces` rows
name the target, and every file row's `original_path` keeps the tree path,
so the whole path stays in the manifest.
[§FS-restore.2](../../../requirements.md#2-layout) [§FS-restore.3](../../../requirements.md#3-publication)

**Why not refuse.** The encoded name spends 5 bytes on each `/` of a
boundary path, so a worktree whose path has 189 bytes and 15 slashes already
passes 255, and restore refused it as an unrepresentable name, `--allow-partial` or
not. The vault is append-only: the disposal deleted nothing, but its bytes
could never be restored, which is what a disposal exists to prevent. The
name is histor's own composition, not a name the worktree held, so histor
can choose another.

**Why the start of the name.** The start keeps the target's kind and the
top of its path, so the directory still reads and sorts as the target it
holds. A cut from the end would keep the worktree's own name, but could
begin with `-` or `.`, which a shell reads as an option or hides. Cutting
on a whole character and outside an escape keeps the kept part valid UTF-8
and free of a dangling `%`.

**Why `%~`.** Every `%` of an encoded name begins `%25` or `%2F`, so `%~`
occurs in no encoded name: a fallback name is never the name of another
target, and decoding it as a target fails instead of naming a wrong one.

**Why SHA-256, cut to 128 bits.** It is the hash histor already names every
object with, so no dependency is added and `sha256sum` checks the name
against the target the manifest records. Paths with a long common prefix
share the kept part, so the hash alone tells them apart; 64 bits would let
someone who chooses worktree paths find a collision in about 2^32 tries,
while 128 bits put it at 2^64, out of reach.

**Why a constant limit.** 255 bytes is `NAME_MAX` on Linux and macOS. Asking
the destination's file system instead would make the name depend on where
the restore is written, so the same disposal could restore under two names,
and the plan, made in full before anything is staged, would depend on the
destination. A destination with a smaller limit still refuses, `io_failed`,
when the name is written.

**Why the manifest.** A file written into the directory would sit among the
worktree's own files and could collide with one of them; the manifest is
where restore already says where every file came from.
