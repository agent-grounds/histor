# DF-rewriter-is-not-a-producer: a work that rewrote an entity is not its work

**Decision.** The trace walk follows `rewrites` into a work only from the
work's side. When the query reaches an entity before any work and a work W
`rewrites` it, W is a node of the answer with that `rewrites` relation, but it
is not one of the query's works: the walk goes on from W to nothing, W reaches
no record, and neither the `work_unknown` grading nor the PR block counts it.
A commit nobody bound, pushed over under W, still answers `work_unknown`, and
`--format pr` lists no `Histor-Work: W` for it. A query that names W, or that
reaches W through any other relation, has W as its work as before, and from W
the walk reaches the heads W rewrote.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-hook.2](../../../requirements.md#2-pre-push)

**Why.** A push asserts nothing about who produced the head it replaces
([§DF-push-rewrites](push-rewrites.md#df-push-rewrites-a-push-relates-a-replaced-head-to-the-pushing-work-by-rewrites)), but a walk that entered W through
`rewrites` made W the head's only work: the missing producer stopped being a
gap and the PR block claimed the head for W. Keeping W as a node keeps the
fact the push recorded; keeping it out of the component keeps that fact from
standing in for a producer. The rule reads only the relation type the cut
already holds and adds no option, so the same cut gives the same bytes.
