# DF-replica-commit-unit: home commits one record at a time, with the erasures it needs

**Decision (agora histor-server, V-A10, V-A11).** The unit home commits is one
record, extended through the erasure records its objects need. Each unit is
sent from a consistent cut with a final erasure check just before it is sent
and committed; uncommitted staging is discarded. The limits start at 120
seconds without progress, three hours per session, a 60-second lock wait and
one session per sender. A unit too large for the enrolled limit is refused
before any object byte streams, with a named code. The work home does per
session does not grow without bound: `need` is paged, `max_record_bytes` is a
finite value the owner enrolls and the session negotiates, an alert fires at
half of it, and the chain and erasure view is built once per session and
rechecked under the lock. [§FS-replica.5](../../../requirements.md#5-commit-units) [§FS-replica.13](../../../requirements.md#13-limits-and-suspension)

**Why.** A one-record unit keeps the receiver's atomic step small and makes a
cut-off session lose at most one record's worth of transfer. Carrying the
erasure with the record whose object it withholds means a secret erased a
minute ago is never shipped, and the unit is admitted with the object `gone`
rather than refused for missing bytes. A record past the enrolled limit is
refused at the start, and reported on every run, so the scope shows why it
stalls instead of retrying for ever; the origin keeps custody while the owner
measures and enrolls a new bound or capture is fixed.

**Rejected.** Retrying an oversized unit silently, and growing the limit
automatically, which a hostile input could push as high as it liked.
