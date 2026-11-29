# DF-thin-bundles: bundles are self-contained unless a custodian retains the base

**Decision (R3).** Revision custody stores git bundles. A generic scope makes
them self-contained. A scope may make them thin, but only against refs it
declares as custodians: an identified custodian, or its successor, committed
to retaining the object and ancestor closure of the tips histor observed. A
fleet that keeps a protected main branch declares that branch alone.
[§FS-revisions.4](../../../requirements.md#4-bundles) [§FS-revisions.5](../../../requirements.md#5-choosing-a-base) [§FS-scope-file.3](../../../requirements.md#3-keys)

**Why.** A thin bundle is small because it leans on bytes held elsewhere, so
it is only as good as the promise that those bytes stay. A protected branch, a
URL or a pull-request target is not that promise: branches are renamed,
deleted and force-pushed. A custodian declaration makes the dependency
explicit, the receipt says so with `held_dependent`, and recovery names the
custodian it needs. Without a declaration, the bundle carries everything.

**Zero distance.** A commit at its custodian's base holds no bundle at all:
the custodian retains the whole revision. Recovery therefore needs that commit
exactly as it needs a bundle's base: restore takes it from `--code-base` into
`repo/<repo-key>/`, or refuses with `bytes_missing` and, under
`--allow-partial`, reports the gap. A receipt that names a revision is never
answered by an empty tree. [§FS-restore.5](../../../requirements.md#5-missing-bytes)

**Partial.** One bundle that misses its base never keeps another out:
`--allow-partial` materializes `repo/<repo-key>/` from every bundle and
zero-distance commit whose prerequisites resolve, in a code base or as a tip of
a bundle that itself resolves, and leaves a gap for the rest. A self-contained
bundle therefore always restores; the alternative, an all-or-nothing
repository, exported an available revision as no repository at all.
[§FS-restore.5](../../../requirements.md#5-missing-bytes)
