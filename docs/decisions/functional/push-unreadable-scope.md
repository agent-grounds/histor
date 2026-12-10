# DF-push-unreadable-scope: a push that would lose a head stops while a scope that may enroll it cannot be read

**Decision.** When the pre-push hook finds no loadable scope that enrolls the
repository, but an authorized scope's scope file is there and cannot be
loaded, and the push replaces or deletes a remote head, the hook refuses with
the refusal any verb gives that scope, the first in name order, exit 2, so git
stops the push and nothing is kept. The `detail` adds the way past: fix the
scope file and push again. A push that replaces no remote head still passes
with nothing said. [§FS-hook.2](../../../requirements.md#2-pre-push) item 5

**Why not as commit-msg does.** The commit-msg hook lets a commit through and
reports the trailer it could not add on stderr
([§DF-hook-unreadable-scope](hook-unreadable-scope.md#df-hook-unreadable-scope-a-binding-lost-to-an-unreadable-scope-is-reported-not-silent)): the commit stays in the repository, and the
missing link can be declared afterwards. A replaced or deleted remote head is
the one thing pre-push exists to keep ([§FS-hook.2](../../../requirements.md#2-pre-push) item 1): once the push
lands the remote no longer has it, and the clone may not either, so a note on
stderr would be read after the loss it reports. The file that cannot be
loaded may be the one that enrolls the repository, and its `on_failure`
cannot be read; `refuse`, the value `init` writes
([§FS-scope-file.2](../../../requirements.md#2-generic-defaults) item 3), is the reading that loses nothing, and it is
what `--scope` naming the same scope already gave. The stop is cheap to undo:
fix the file and push again, or push with `--no-verify` knowing nothing is
kept.

**Limits.** Only a scope file that is there counts: a name in
`HISTOR_SCOPES` with no scope file enrolls nothing and never stops a push. A
push that only fast-forwards or creates refs passes, since there is nothing to
keep whichever scope enrolls the repository ([§DF-push-fast-forward](push-fast-forward.md#df-push-fast-forward-a-fast-forward-push-keeps-nothing)).
