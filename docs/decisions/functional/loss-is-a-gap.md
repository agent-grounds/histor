# DF-loss-is-a-gap: a recorded loss stays a gap in every answer that reaches it

**Decision (D10).** Trace reaches a `loss` record through the target of a lost
item or through the record's `work` array, and emits one gap row with code
`loss` per lost item: its subject is the item's target, its detail the reason
given to `--allow-loss`, its evidence the loss record. The answer is then
`partial`. An empty or whitespace-only reason is refused, exit 2, so the
detail always says why. [§FS-workspace.3](../../../requirements.md#3-loss) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** `--allow-loss` exists so a person can go on after bytes could not be
held, not so the hole disappears. A loss body carries no relations, so without
this rule only `log` and `show` would name it and the work would answer
`complete` over bytes histor never held. The gap reuses the record histor
already wrote; no new relation or coverage source is added, and the same chain
prefix still gives the same bytes.
