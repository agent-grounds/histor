# DF-replica-policy-kinds: each record kind carries a policy exactly where histor's writer puts one

**Decision (agora histor-server, V-A13, V-C14, V-C05).** A `bind`, `capture` or
`loss` needs an allowed, pinned, non-null policy; a genesis, `declare`,
`erase-intent` or `erase-complete` needs a null policy and passes its own
structural checks, among them the link from each `erase-complete` to its intent
and targets. Home enforces this at admission against the policies the owner
pinned, and local verify enforces the part that needs no pin as
`record_invalid`. [§FS-replica.6](../../../requirements.md#6-admission) [§FS-verify.2](../../../requirements.md#2-what-it-checks)

**Why.** Today's verify accepts a capture with a null policy, and a capture
whose pinned policy names one tree while its payload names another: it checks
shapes and hashes, not where a capture came from. No honest writer produces a
null-policy capture, so refusing one costs nothing and catches some forgeries
and bugs. The rules are enumerated from histor's writers and its record
schema, not inferred from whether a policy happens to be present.

The pin is a tripwire, not provenance. The policy object is the whole scope
file table, so any edit of the scope file, even turning on a witness, gives
later records a new policy id, and a home pinned to the old one refuses them
as `policy_unpinned` until the owner pins the new one. That catches the
owner's own unreviewed edits. It does not catch a forger, who can copy a
pinned id onto a record carrying another organization's files.

**Rejected.** Admitting a null-policy capture on scope, chain and hash alone:
the forgery it lets in costs the honest writer nothing to refuse.
