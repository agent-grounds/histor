# DF-reconcile-reasks-unmerged-prs: keep --all asks the forge again for each held pull request not yet merged

**Decision (E2E r3).** With a forge source and not `--offline`, `keep --all`
asks the forge again for each pull request the scope holds whose newest
observation's block names a work some record of the scope names and whose
state is not `MERGED`, and keeps the answer as `keep pr:…` keeps it. A pull
request the forge cannot answer adds no item and is reported by a
`source_unavailable` finding that withholds nothing.
[§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) [§FS-sources.6](../../../requirements.md#6-forge)

**Why.** A pull request merged by a person after the caller's own keep, as
when a review gate stops an automated merge, otherwise stays `open` in every
answer and its landing is never recorded. The reconcile is the step that runs
without the caller, so it is where the later observation belongs. The set is
the scope's own records, the same rule the reconcile applies to commits
([§DF-reconcile-keeps-trailered-commits](reconcile-keeps-trailered-commits.md#df-reconcile-keeps-trailered-commits-keep---all-holds-the-commits-that-carry-a-work-the-scope-holds)), so an unchanged forge answers the
same bytes and a repeat is the same record. A forge outage loses nothing that
is held, so it neither refuses the reconcile nor withholds its receipt; the
finding says which observation was not renewed.

**Alternatives.** Searching the forge for pull requests whose description
names a work was rejected: it adds a query and a dependence on the forge's
search index, and every pull request the integration opens is kept when it is
opened. Asking again for every held pull request, merged or not, was rejected:
a merged pull request's merge commit and landing never change, and the calls
grow with the scope's whole history. Refusing on a forge failure was rejected:
one unreachable forge would then block the custody of every root and session.
