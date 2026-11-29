# DF-restore-staging-reclaimed: a dead restore's staging is reclaimed by the next restore

**Decision.** Restore holds an exclusive lock on its staging directory, the
hidden sibling `.<NEW-DIR>.histor-staging-<hex>`, from creating it until it
publishes or discards it. Before it stages, a restore removes every staging
sibling of the same destination whose lock it can take. A sibling whose lock is
held stays, and so does any name restore does not write. There is no verb for
it, no age threshold and no report.
[§FS-restore.3](../../../requirements.md#3-publication)

**Why.** A restore killed before its rename leaves recovered bytes, secrets
included, in a hidden directory nothing records, outside the vault's closure
([§FS-erase.3](../../../requirements.md#3-rules) item 4), so an erasure could
never reach them. Restore takes no scope lock, so the vault's rule
([§DF-staging-reclaimed](staging-reclaimed.md#df-staging-reclaimed-the-locks-next-holder-reclaims-staging))
does not cover it; the same argument does, one lock per staging directory: the
kernel releases a killed process's lock, so a lock that can be taken is proof
that no restore still fills that directory, with no timestamp and no window in
which a live staging could go. Reporting the leftover instead would add an
output field and leave the bytes for a person to find.
