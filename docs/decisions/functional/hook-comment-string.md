# DF-hook-comment-string: the commit-msg hook reads comments with the comment string of the git that runs it

**Decision.** The commit-msg hook reads `core.commentChar` and
`core.commentString` with the calling git's own configuration, its system,
global and repository files and its `git -c` values, and hands each value it
finds, in the order git reads them, to every git it runs on the message. So
`git stripspace` decides that a message is empty, and
`git interpret-trailers` finds the `git commit -v` scissors line, with the
string git wrote them with, and the hook skips comment lines with the same
string when it moves a body trailer. It reads no other key that way: every
other git call histor makes still ignores system, global and environment
configuration ([§AR-git](../../architecture/git.md#ar-git-git-through-its-command-line-never-into-the-source)). [§FS-hook.1](../../../requirements.md#1-commit-msg) item 2

**Why.** Git writes its comment lines and its scissors line with that string,
and cuts the message at the scissors line it wrote. Read with `#` while git
wrote `;`, a comment-only message is not empty, so a binding committed the
trailer alone where git would have aborted the commit
([§DF-empty-message](empty-message.md#df-empty-message-an-empty-commit-message-stays-empty-under-a-binding)), and under `git commit -v` the trailer went below the
diff, which git cuts away, so the commit kept no trailer at all. Unlike
`commit.cleanup`, which `git commit --cleanup` overrides where no hook can
see it, the comment string reaches a hook whole: git takes it from its
configuration alone, and passes a `git -c` value on to the hook's
environment. Reading these two keys only keeps the runner's determinism: no
user's trailer, blame or diff setting reaches an answer.

**Limits.** `auto` lets `git commit` pick, per commit, a character no line of
the message starts with, and writes that choice nowhere a hook can read; the
hook reads `auto` as `#`, as git itself does outside `git commit`.
