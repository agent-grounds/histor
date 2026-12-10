# DF-empty-message: an empty commit message stays empty under a binding

**Decision (D21).** The commit-msg hook prints a message unchanged, even when
every binding condition holds, when git will abort the commit as empty: when
git's default cleanup leaves nothing of the part above the first scissors line
(`# ------------------------ >8 ------------------------`), which is what
`git commit -v` adds above its diff. That cleanup drops comment lines
(`git stripspace --strip-comments`) when git runs an editor and keeps them
(`git stripspace`) when it runs none, as under `-m`, `-F` or `--no-edit`; git
tells a hook which by setting `GIT_EDITOR=:` exactly when it runs none. So
`git commit -m '#42 fix the parser'`, which git commits as written, gets the
trailer, and a comment-only template left in an editor does not. Git's test
for an empty message skips every line that starts `Signed-off-by: `, so a
message of nothing else, as `git commit -s` leaves one the author did not
write, is empty too and stays unchanged. [§FS-hook.1](../../../requirements.md#1-commit-msg)

**Why.** Git aborts a commit whose message is empty after cleanup. A trailer
appended to such a message makes it non-empty, so a binding would turn an
aborted commit into one whose whole message is `Histor-Work: W`. The hook adds
custody to commits the author meant to make; it does not decide that a commit
happens, and it does not drop custody from one git makes: reading every `#`
line as a comment would leave `#42 fix the parser` committed without its
trailer. The hook cannot see `--cleanup` or `--allow-empty-message`, and
`commit.cleanup` lives in the user's global config, which histor's git runner
ignores ([§AR-git](../../architecture/git.md#ar-git-git-through-its-command-line-never-into-the-source)), so it follows git's default: a
deliberately empty message under `--allow-empty-message` is committed without
the trailer, and a `GIT_EDITOR=:` the caller exported reads as no editor.
