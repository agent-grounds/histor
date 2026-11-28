# DF-root-identity: a rhei root is its directory, not its path

**Decision.** A rhei root's id is the first 32 hex digits of the SHA-256 of
the origin id and the root directory's inode and birth time. Histor writes
nothing into the root to mark it. [§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps) [§FS-begin.2](../../../requirements.md#2-which-work)

**Why.** Rhei gives a root no identity of its own, and R1 needs one: a new root
at a reused path must bind a new work, and a detached retry of the same root
must reuse its work. The path cannot tell a recreated root from the old one,
and a marker file would be a write into the source workspace. A directory's
inode and birth time change when it is recreated and survive a rename. Where
the filesystem keeps no birth time, the inode alone decides, which a recreated
directory may reuse; that is a documented residual risk.

**Alternatives.** A path-derived id was rejected because it binds a new root
to an old work. Rhei's own budget uuid exists only for projects with budgets.
