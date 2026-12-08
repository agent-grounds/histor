# DF-replica-signed-ack: an erasure reaches home only by a signed acknowledgement the sender verifies

**Decision (agora histor-server, V-A16).** Home never deletes erased bytes on
its own. The owner reviews an erasure and confirms it from a console no agent
controls; the host records that decision as a host-signed control record, and
`replica erase-confirm` deletes the targets from the replica. Once the host's checks see the bytes gone from
the live copy, the host's signer signs `{scope, epoch, intent, targets_digest,
milestone: live_removed, snapshot}`, and the protected sender counts the
erasure as delivered only after verifying that signature against its own
pinned verifier. [§FS-replica.10](../../../requirements.md#10-erasure-at-home) [§FS-erase.3](../../../requirements.md#3-rules)

**Why.** A receiver-carried acknowledgement is only a notification: a
compromised receiver could acknowledge an erasure it never carried out. A
signature by a key the receiver cannot use, checked by a sender whose key the
agents cannot use, binds the acknowledgement to the intent and its exact targets.
It attests live removal only; snapshots and backups expire on their own
schedule, which the host records. An exploited receiver can still delete
bytes physically, and the host's checks record that as a compromise finding,
not as an erasure.

**Rejected.** An opaque acknowledgement the receiver carries unsigned, and an
acknowledgement that is an empty file named after the intent: neither is
evidence that anything was removed.
