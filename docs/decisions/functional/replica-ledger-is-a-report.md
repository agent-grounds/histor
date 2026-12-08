# DF-replica-ledger-is-a-report: the home's ledger reports sessions and proves nothing

**Decision (agora histor-server, V-A15).** The receiver's ledger is an
untrusted report of sessions. It is shown apart from the last captured head,
the last independently checked head and the last signed recovery snapshot,
and the home alerts for an enrolled scope that gets no ledger line for 48
hours. [§FS-replica.7](../../../requirements.md#7-ledger)

**Why.** Anything that can talk to the receiver, and the receiving uid itself,
can make the ledger say what it likes, so its lines are never evidence of
custody or of complete capture. The list of scopes a sender offers comes from
a configuration on the origin side; home's own enrollment decides what should
be arriving, so a scope that goes silent raises an alarm instead of vanishing
quietly. The ledger is written after `HEAD` and outside the append's steps, so
custody never depends on it, and it is split by month so that no ledger file
outgrows the file-size limit the site sets on the receiver.

**Rejected.** Trusting the origin's scope list, and reading ledger freshness
as evidence that capture is complete.
