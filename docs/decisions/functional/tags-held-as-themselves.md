# DF-tags-held-as-themselves: an annotated tag is held as the object it is

**Decision.** A revision is the object its target names, which must peel to a
commit. An annotated tag is held as the tag object, with its commit's closure,
and the item's target is the tag's oid; it is never peeled to the commit. The
pre-push hook keeps a replaced remote head this way, so a pushed-over tag is
the tag object the remote held. At zero distance from a custodian base the
tag object is still the delta, and because git writes no prerequisite for a
delta without commits, its bundle is cut at the base's parents.
[§FS-revisions.4](../../../requirements.md#4-bundles) [§FS-hook.2](../../../requirements.md#2-pre-push)

**Why.** Peeling held a different object than the one named: the tag object,
its message and signature were lost, and a trace of the remote's oid found
nothing. Holding what git names is the smallest rule that answers the same
question with the same bytes, and a commit target is unchanged by it.
