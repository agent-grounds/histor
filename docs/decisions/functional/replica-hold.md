# DF-replica-hold: new records wait a day from the sender's first sight of them

**Decision (agora histor-server, V-A18).** The sender holds each scope's new
records for at least 24 hours counted from its own first observation of them,
recorded before every run's transport starts. Only an attended run, with a
terminal on stdin, may shorten the hold, as a migration's first send does. The
sender refuses with `origin_rewritten` when any head it observed and retained
is no longer on the origin's chain, an equal-seq or longer fork included. The
local receipt is still enough for a disposal. [§FS-replica.9](../../../requirements.md#9-the-sender)

**Why.** A secret erased the same day is never sent, provided the sender sees
the erasure take effect before it sends those bytes; the hold cannot retract
bytes already sent. The clock is the sender's own, because record times are
written by whatever writes the origin vault, and an agent can backdate them.
Recording the observation before the transport starts means a run whose
connection fails still starts the clock and still checks ancestry, so a fork
made between two failed attempts is seen. Disposal does not wait for home: a
home outage must not block workspace cleanup on the origin.

What remains is in the residuals: during the hold, a disposed workspace's
only copy is the agent-writable origin vault, and a fork that appears and
vanishes between two runs is not seen.

**Rejected.** Counting the hold from the record's own time, which an agent
can forge; and making disposal wait for home's receipt.
