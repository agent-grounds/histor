# DF-empty-message: an empty commit message stays empty under a binding

**Decision (D21).** The commit-msg hook prints an empty or comment-only
message unchanged, even when every binding condition holds. A message is
empty when `git stripspace --strip-comments` leaves nothing of the part above
the first scissors line (`# ------------------------ >8 ------------------------`),
which is what `git commit -v` adds above its diff. [§FS-hook.1](../../../requirements.md#1-commit-msg)

**Why.** Git aborts a commit whose message is empty after cleanup. A trailer
appended to such a message makes it non-empty, so a binding would turn an
aborted commit into one whose whole message is `Histor-Work: W`. The hook adds
custody to commits the author meant to make; it does not decide that a commit
happens. The hook cannot see git's cleanup mode or `--allow-empty-message`,
so it follows git's default: a deliberately empty message under
`--allow-empty-message` is committed without the trailer.
