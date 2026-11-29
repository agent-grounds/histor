# DF-unheld-cut: a cut no authorized chain holds is refused

**Decision.** An unqualified read (`trace`, `show`, `log`, `restore`) given
`--at RECORD` probes only the authorized scopes whose chain holds RECORD.
When none does, the read is refused with `selector_invalid` `--at names no
record of the chain`, exit 2, the refusal it gets under `--scope` or with one
authorized scope. [§FS-identifiers.7](../../../requirements.md#7-ambiguity-and-absence) item 3 [§FS-trace.3](../../../requirements.md#3-a-cut)

**Why.** A record id belongs to one chain, so `--at` already says which scope
the caller means, and a cut that no chain holds is a usage error whatever the
scope count. Before, each scope's probe silently failed on the bad cut, no
scope matched, and the read answered `no_record` (trace) or `bytes_missing`
(show): a typo in `--at` turned held data into an answer that says nothing is
held, and the same question gave different bytes depending on whether
`--scope` was named.

**Alternatives.** Staying `selector_ambiguous` when the selector matches in
several scopes would at least not deny the data, but it sends the caller to
`--scope`, which then refuses the cut anyway. Ignoring the cut for scopes that
do not hold it was rejected: the answer would come from a different chain
than the one asked for.
