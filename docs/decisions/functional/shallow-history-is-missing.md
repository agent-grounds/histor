# DF-shallow-history-is-missing: a shallow clone lacks the history below its cut

**Decision.** A revision kept from a shallow clone, by `keep`, by a
disposal or by the pre-push hook, is missing when its bundle would reach a
commit the clone holds shallow: one whose parents git hides, listed in git's
own `shallow` file. Its objects are missing like any others: the call
refuses, or under `on_failure = "warn"` records a durable unheld observation
([§FS-keep.5](../../../requirements.md#5-strictness)), and the detail names the commit and `git fetch --unshallow`. A
revision whose bundle stops above the cut, as a thin one cut at a
custodian's base above it does, is held as from any clone.
[§FS-revisions.4](../../../requirements.md#4-bundles) item 6

**Why.** Git reads a shallow commit as a root, so `git rev-list --objects`
in the clone found every object present and histor went on to build the
bundle, in a scratch repository that knows no cut. There git could not read
the missing parents, and the keep refused `custody_refused` with git's own
error, even under `warn`, where a revision that cannot be held must leave an
unheld observation and pass. A pre-push hook in a shallow CI clone thereby
stopped a push the scope said to let through. The bundle cannot hold history
the clone does not have, and git writes no prerequisite for a parent it
cannot read, so the revision is missing; naming the shallow commit says why,
which a plain `git fetch` would not cure.
