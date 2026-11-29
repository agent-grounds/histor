# DF-hook-unreadable-scope: a binding lost to an unreadable scope is reported, not silent

**Decision (E2E r2).** When a commit is bound (`HISTOR_WORK` well formed,
`HISTOR_WORKTREE` its top-level) and the commit-msg hook adds no trailer while
a scope it consults cannot be loaded, the one `--scope` names or any
authorized scope, the hook still prints the message unchanged and exits 0, but
writes one `histor.error.v1` envelope with `exit_code` 0 to stderr: the
refusal any verb would give for the first such scope, which names its scope
file and the error, such as the TOML parse error.
[§FS-hook.1](../../../requirements.md#1-commit-msg) item 4

**Why.** A hook that blocks commits over a configuration slip turns custody
into an obstacle, so the commit goes through. But silence loses the binding
of every commit until someone happens to run another verb and sees the parse
error. Git shows a hook's stderr at the commit, so the envelope makes the loss
visible where it happens, in the one stderr form histor already writes;
`exit_code` 0 says it refused nothing. An unbound commit consults no scope
and stays silent, and a commit that got its trailer lost nothing.
