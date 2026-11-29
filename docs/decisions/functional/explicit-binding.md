# DF-explicit-binding: a work is bound explicitly at each covered launch

**Decision (R1).** A work id reaches a process only through an explicit
binding at its launch: `histor begin` sets `HISTOR_WORK` and `HISTOR_WORKTREE`
in the child's environment, and the commit hook stamps the trailer only when
the commit's canonical top-level equals the bound worktree. Nothing persists in
repository configuration, a launch with neither `--rhei` nor `--work` mints a
fresh work even when one is inherited, and a nested child never changes its
parent's binding. A join with `--work E` names a work the scope has already
recorded; a well-formed id the scope has never recorded is refused before
anything is bound. A root's scope never binds into a worktree whose
repository another scope enrolls: that bind would record a repository on the
wrong side of an ownership line, so it is refused as any explicit scope
overriding a known owner is. A worktree no scope enrolls has no owner to
override, so it binds in the scope the launch names: the root's, or
`--scope`'s, whether or not a root is given. [§FS-begin.1](../../../requirements.md#1-the-binding-environment) [§FS-begin.2](../../../requirements.md#2-which-work) [§FS-hook.1](../../../requirements.md#1-commit-msg)

**Why.** A trailer is public and permanent. Inheriting a parent's work by
default, or keeping it in repository configuration, would stamp unrelated
commits with the wrong work, and a commit cannot be corrected once it has
landed. An explicit binding checked against the worktree costs one flag at
each covered launch and can never silently cross into another tree. A raw
process that still inherits an old binding in the same tree is the one
residual risk, and it is documented rather than guarded.
Refusing an unrecorded join keeps a mistyped id out of the trailers, by the
same rule a link endpoint follows. Refusing a foreign worktree keeps a bind
record, and the trailers it licenses, inside the one scope that owns the
repository. [§FS-scope-file.5](../../../requirements.md#5-ownership)

**Alternatives.** A setting that chose between inheriting and minting
(`nested_binding`) was dropped: R1 has exactly one behavior, so a setting
would have one legal value. [§DF-one-scope-vocabulary](one-scope-vocabulary.md#df-one-scope-vocabulary-one-scope-file-with-no-one-value-settings)
