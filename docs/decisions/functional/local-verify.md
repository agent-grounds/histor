# DF-local-verify: verify is local, and a changed store always reports

**Decision (D06).**

1. Verify reads only local files. It takes a witness checkpoint with
   `--witness-file` and never fetches; fetching is the caller's step.
   [§FS-verify.1](../../../requirements.md#1-local-only) [§FS-witness.4](../../../requirements.md#4-verifying)
2. Whenever a call changed the store, stdout carries the `histor.result.v1`
   result, receipt included, even when a later step such as witness
   publication failed; stderr then carries `histor.error.v1` and the exit is 1.
   When nothing changed, stdout is empty on error. [§FS-cli.5](../../../requirements.md#5-the-store-is-never-silent-about-a-change)
3. `index_missing` and `index_stale` are informational; `index_inconsistent`
   always fails; `record_invalid` covers shape and cardinality. [§FS-verify.3](../../../requirements.md#3-findings)

**Why.** A verify answer is then a pure function of local bytes, so the same
vault always verifies the same way. And a receipt is never lost to a failure
that happened after custody was already durable.
