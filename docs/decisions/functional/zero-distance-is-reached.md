# DF-zero-distance-is-reached: a commit held at zero distance is reached through its item

**Decision.** A record with an item in status `held` or `held_dependent` is
reached by a query whose component holds that item's target, and log lists it
for that target, whether or not its tree has an entry for it. Under thin
bundles a commit at zero distance from a custodian tip is held with no bundle
and so no tree entry; the record still holds it, as a prerequisite of its
repo-key. `histor keep --repo CHECKOUT main` after the merge, with no work,
is the case: trace of the landed commit answers `partial` with the gap
`work_unknown`, log lists the keep, and restore with a code base writes the
commit into `repo/<repo-key>/` as `refs/bases/<oid>`.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-log.1](../../../requirements.md#1-selection) [§FS-restore.7](../../../requirements.md#7-the-recovery-check)

**Why.** The walk reached a keep without a work only through the top-level
directories of its tree, and a zero-distance item writes none, so the record
that gave a receipt for the commit was invisible to every reader: trace
answered `no_record`, log listed nothing and restore refused
`bytes_missing`, and the remedy the recovery check documents for `LANDED` did
nothing. That contradicts [§DF-held-is-an-answer](held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer). Reaching the record
through its held item follows the rule unheld and lost items already follow
([§DF-unheld-is-reached](unheld-is-reached.md#df-unheld-is-reached-an-unheld-observation-is-reached-through-its-target)), adds no state and writes nothing new, so the
same cut still gives the same bytes.
