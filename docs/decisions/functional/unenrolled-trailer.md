# DF-unenrolled-trailer: a commit no scope enrolls follows the scope that recorded its work

**Decision.** The commit-msg hook reads `[links] commit_trailer` from the
bound scope. That is the authorized scope that enrolls the commit's
top-level. When no authorized scope enrolls it, as for a scratch worktree
that `histor begin --rhei ROOT --repo DIR` bound through a root, the bound
scope is the one whose vault records the work: the scope `--scope` names,
or else the one authorized scope that does. No such scope, or several, adds
no trailer. [§FS-hook.1](../../../requirements.md#1-commit-msg) [§FS-begin.1](../../../requirements.md#1-the-binding-environment)

**Why.** Begin accepts a worktree no scope enrolls and records the bind in
the root's scope, so the binding is valid and the work is known. Reading the
setting only from the worktree's owner left such a commit without its
trailer, even with `--scope`, and nothing said so. The work id is the one
link the hook has to the bind, and the vault that recorded the work is the
one scope that licensed the binding. It adds no environment variable and no
repository configuration, and an enrolled worktree is unchanged, since begin
already binds it only in its owner.

**Alternatives.** Falling back to `--scope` or the only authorized scope
without asking which vault records the work would stamp a trailer under a
scope that never saw the bind, and would add none once several scopes are
authorized. Passing the scope to the child in a new `HISTOR_SCOPE` variable
widens the binding environment that [§FS-begin.1](../../../requirements.md#1-the-binding-environment) item 1 keeps to two
variables.
