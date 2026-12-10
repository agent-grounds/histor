# DF-bundle-carries: a bundle holds every commit it carries

**Decision.** A held revision's bundle holds every commit it carries, not
only its head. The keep lists them in the item's `carries`, the commits
reachable from the target and not from the bundle's prerequisites, and reads
each one's `Histor-Work:` trailers as it reads the target's, recording that
commit `part-of` each well-formed work. Trace and restore reach the record
when a carried commit is a seed of the walk: a git id the query names, or a
blamed revision. Carrying relates the commit to nothing, so the walk matches
it against the seeds only, apart from the oldest record that holds a
revision of the component
([§DF-oldest-holder](oldest-holder.md#df-oldest-holder-a-revision-the-walk-reaches-is-held-by-the-oldest-record-that-holds-it)). A carried commit without a trailer answers
`partial` with `work_unknown` and the bundle as its artifact; restore exports
that bundle. A commit a held bundle carries, its tip or one in its item's
`carries`, also supplies another bundle's prerequisite, so an older thin
bundle of a revision later kept self-contained resolves without a code base.
Verify reads a prerequisite the same way, so it never calls such a base an
external dependency, nor `dependency_missing` from a code base that lacks it.
[§FS-restore.5](../../../requirements.md#5-missing-bytes) [§FS-verify.2](../../../requirements.md#2-what-it-checks)
[§FS-revisions.4](../../../requirements.md#4-bundles) [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.10](../../../requirements.md#10-resolving-the-query) [§FS-restore.1](../../../requirements.md#1-forms)

**Why.** Only a keep's target counted as held, so the non-tip commits of a
kept branch, every rebased commit of a ship sequence and the root commit of
a self-contained bundle answered `no_record` and restore refused them, while
the vault held their bytes and their trailers. That contradicts
[§DF-held-is-an-answer](held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer). Recording at keep time keeps trace off the source
repository and off the bundles, and gives the same bytes for the same cut.
Matching carriage against the seeds only stops every later self-contained
bundle, which carries all history, from being reached from every older
entity. The list grows with a self-contained bundle's history; a thin
bundle bounds it at its base. Counting only tips as supplied bases refused
the ship sequence's own idempotent re-keep after the base branch moved: the
self-contained bundle held the thin one's base, yet restore reported it
missing. A resolved bundle brings every ancestor of its tips, so whatever a
keep listed as carried below such a tip is present.
