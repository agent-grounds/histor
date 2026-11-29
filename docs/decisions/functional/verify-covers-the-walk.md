# DF-verify-covers-the-walk: a selector verifies what its walk reaches

**Decision (E2E r2).** `verify SELECTOR` checks the objects of every record
`log SELECTOR` lists and of every record the walk trace and restore make for
the same selector reaches, the selector resolved as restore resolves it. A
record query therefore checks the later captures of the root that record
holds, because trace and restore of that record read them too.
[§FS-verify.2](../../../requirements.md#2-what-it-checks) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.10](../../../requirements.md#10-resolving-the-query) [§FS-log.1](../../../requirements.md#1-selection)

**Why.** Verify checked only the records that mention the selector, while
trace and restore walk the whole component. `verify record:R` answered `ok`
while `trace record:R` was `partial` with `object_mismatch` and
`restore record:R` refused, so a passing verify said nothing about whether
the same entity could be recovered. Reusing the walk adds no new notion of
closure: verify checks at least what trace and restore read, and the log
records keep the records that name the selector but no entity, such as a
genesis or an erase record, in the check.
