# DF-bound-root-must-exist: a bound root the child removed is a failed capture

**Decision.** `begin --keep-on-exit` keeps the root it bound, identified as
on disk ([§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps)). When the child removed that directory, or
replaced it with another at the same path, the capture fails with
`bytes_missing`: the report's `capture_status` is `failed`, nothing is
appended, and begin exits 1 when the child succeeded.
[§FS-begin.5](../../../requirements.md#5-keep-on-exit-and-the-report)

**Why.** The walk read a missing directory as an empty one, so begin appended
a capture with an empty tree, its item `held` and `workspace` coverage
`present`, and reported `held`. That receipt claims custody of bytes histor
never saw, which breaks reproducibility: restore then answered `noop` for a
root that had files. A missing file of a root already refuses
([§FS-workspace.3](../../../requirements.md#3-loss)); a missing root is every file missing, so
it refuses the same way. Treating the directory's identity, not its path, as
the root follows the rule that a new root at a reused path is a new root, and
adds no option: workspace custody stays strict ([§FS-keep.5](../../../requirements.md#5-strictness)).
