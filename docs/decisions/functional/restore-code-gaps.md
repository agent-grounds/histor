# DF-restore-code-gaps: a code id no repo/ holds is a gap that never refuses

**Decision.** Every code id `BUILD.json` lists is an object of some
`repo/<repo-key>/`, or `manifest.json` carries a `code_unheld` gap with that
revision as subject. A commit reaches `repo/` only as held bytes: a held
bundle with its ancestors, a commit held at zero distance, or a prerequisite a
code base supplies for them. A landed commit that a pull-request observation
only names is held once a record holds it, for instance by keeping the base
branch after the merge (`histor keep --repo R main`), whose bundle the walk
reaches as the commit's oldest holder
([§DF-oldest-holder](oldest-holder.md#df-oldest-holder-a-revision-the-walk-reaches-is-held-by-the-oldest-record-that-holds-it)); restore never fetches it. The gap never refuses, with or without `--allow-partial`, and does not
change the result's item.
[§FS-restore.5](../../../requirements.md#5-missing-bytes)
[§FS-restore.7](../../../requirements.md#7-the-recovery-check)
[§FS-trace.6](../../../requirements.md#6-gap-codes)

**Why.** `BUILD.json` names the code a build used, and the recovery check diffs
`REVIEWED` against `LANDED` in `repo/`. A tree that lists a commit it cannot
produce, with no gap, reads as complete when it is not. Fetching an unheld
commit from a `--code-base` would make the tree depend on bytes no record
claims any custodian retains, which is the unheld window reproducibility
forbids; holding it is a keep the caller already has.

**Alternatives.** A `missing_required` gap would refuse a work's restore over
a commit it merely names, which
[§DF-unheld-revision-restore](unheld-revision-restore.md#df-unheld-revision-restore-a-revision-no-record-holds-is-a-gap-not-a-receipt)
rejects; only the query's own revision refuses. Checking held items alone,
without the restored repositories, would report a commit inside a held bundle,
such as an earlier commit of a pushed branch that a merge landed, as missing
when `repo/` has it.
