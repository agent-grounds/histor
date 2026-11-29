# DF-dispose-covers-workspace: a held disposal covers the workspace source

**Decision.** The workspace item of `keep --dispose DIR` carries a coverage row
`{subject: <its workspace: target>, source: workspace, state: present}`, the
row a rhei root's capture carries for the root. With `--work W` the item is
`part-of` W, so trace of W grades the required source `workspace` on that row.
A file the disposal could not hold is not graded by the row: under
`--allow-loss` it is the `loss` record's gap and the answer is `partial`.
[§FS-workspace.2](../../../requirements.md#2-disposal) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** A disposal is the whole-boundary observation of a workspace, and trace
of its work listed the held files beside a `workspace` gap reading "no retained
observation covers it" whenever the worktree held no rhei root. Writing the
row a root already writes adds no source and no rule: per-subject grading
([§DF-coverage-per-subject](coverage-per-subject.md#df-coverage-per-subject-coverage-is-graded-per-subject)) keeps a root's row and the
disposal's apart, and a loss stays visible through its own record.
