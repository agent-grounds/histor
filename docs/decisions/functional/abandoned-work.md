# DF-abandoned-work: a closed pull request reads as no landing observed

**Decision (E2E round 1).** A pull request whose newest reached observation
says `closed` carries the gap `no_landing_observed`, subject the pull request,
unless a `lands` relation in the answer reaches a pull request that is
`part-of` a work it is `part-of`. The answer is then `partial`.
[§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** The table promised abandoned work the gap, but the rule only fired
for a pull request that said `merged`, so work whose pull request closed with
nothing landed answered with no word that it never landed. Histor's only
retained witness of abandonment is the forge's `closed` state, and it cannot
prove a negative, so the honest reading is the gap: no landing observed in the
retained inventory. A work closed in one pull request and landed by another is
not abandoned, so a landing of the same work answers the closed one; the rule
reads only relations the answer already reaches, so the same chain prefix
gives the same bytes.

**Alternatives.** A gap on every closed pull request was rejected: the common
close-and-reopen flow would leave landed work `partial` forever. A gap on the
work itself was rejected: it needs a walk from the work to its landed
revisions, while the pull request is already the subject the merged case uses.
