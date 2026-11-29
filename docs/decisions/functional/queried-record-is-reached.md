# DF-queried-record-is-reached: a record the query names is reached

**Decision (E2E r2).** A record query seeds the walk with the record itself
as well as the entities it names, and an object query with every record that
names the object. Such a record is reached even when it names no entity, as
when its tree object is erased, so trace answers `partial` with the gap
`erased` for the tree and restore reports the tree as erased, `bytes_missing`
without `--allow-partial` and a gap with it. A record id is matched against
the seeds only: no relation names a record, so it never grows the component.
Restore treats a reached record's own policy, tree and body as required
objects, as trace already grades them.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-trace.10](../../../requirements.md#10-resolving-the-query) [§FS-restore.5](../../../requirements.md#5-missing-bytes) [§FS-erase.3](../../../requirements.md#3-rules)

**Why.** Erasing a capture's tree removes the only place its entities were
named, so the walk from that record found nothing and trace answered
`no_record` while `show` still returned the record, and restore said nothing
recorded reaches it. The record is retained and the erasure is the reason
its bytes are gone, which is what the answer must say. Seeding the record it
names adds no state and no code, and keeps every other answer the same: a
record that names an entity was already reached through it.
