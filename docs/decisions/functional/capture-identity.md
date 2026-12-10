# DF-capture-identity: a capture is recognized by a time-free identity

**Decision.** Every keep computes one `identity` before it publishes a byte:
the SHA-256 of the canonical observation tuple — scope and origin, observation
identity, inventory, effective policy, work, role, review identity and
asserted relations — and records it in the event body. The inventory of a
file target is its tree of content hashes; the inventory of a git target is
its repository, object format, full oid, chosen base and the refs it was
observed under, never the bundle bytes. A file's content hash is taken as the
file is staged, read once under the lock, never from an earlier read. A later
keep with the same identity and record kind reuses the earlier record,
discards what it staged and publishes nothing. Each item carries the identity
a keep of it alone would carry, so a keep that adds no details of its own also
reuses the newest record holding all of its items, such as a root `keep --all`
held beside others. Either is reused only while no newer record observes one
of the keep's targets ([§DF-a-repeat-is-of-the-newest-observation](a-repeat-is-of-the-newest-observation.md#df-a-repeat-is-of-the-newest-observation-a-keep-repeats-only-the-newest-observation-of-each-of-its-targets)).
[§FS-append.1](../../../requirements.md#1-order) [§FS-keep.9](../../../requirements.md#9-the-capture-record) [§FS-append.3](../../../requirements.md#3-idempotency)

**Why.** `observed_at` changes on every call, so the body's own hash can never
recognize a repeat, and time alone must never make a new observation. Git does
not promise identical pack bytes for the same revision across versions or
thread counts, so a bundle's hash would turn a retried keep into a second
record. The identity holds exactly what makes two observations the same, and
nothing that varies between equal ones. Hashing while staging leaves no window
between the bytes the identity names and the bytes held, and keeps memory
bounded whatever a file's size; the price is that a repeat compresses bytes it
then discards.

**Alternatives.** A derived index of identities was left out: a missing or
stale index never establishes a fact, so the authoritative chain is walked. Matching a multi-target record only as a whole was left out: a root kept
alone after `keep --all` held it would be appended twice for one unchanged
observation, and trace would repeat its coverage.
