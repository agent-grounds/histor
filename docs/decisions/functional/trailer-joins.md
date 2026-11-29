# DF-trailer-joins: a held commit's trailer joins it to its work

**Decision (E2E-2).** Keeping a revision reads the `Histor-Work:` trailers of
the commit it holds and records the revision `part-of` each well-formed work,
with basis `recorded` and locator `Histor-Work`. A malformed value joins
nothing, an unheld revision is not read, and trace never reads the source
repository to join a commit. [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)

**Why.** The commit-msg hook stamps the trailer so that an agent-logs-only
scope can still answer which work made a commit; a trailer that is written and
never read leaves a commit made under a binding at `no_record`. Reading it at
keep time puts the join in the same append as the bundle that carries the
message, so the same question gives the same bytes and no answer depends on a
repository that may have moved. `part-of` is the relation `--work` already
writes for a kept item, and `recorded` says the producer wrote it, unlike the
caller's `declared` assertion; both may coexist.

**Alternatives.** Reading the trailer at trace time, from the blamed commit in
the user's checkout, was rejected: it is an unheld window and joins nothing
for a query by commit. A new relation type for trailers was rejected: the
relation vocabulary stays closed. [§DF-small-surface](small-surface.md#df-small-surface-the-smallest-option-set-plus-one)
