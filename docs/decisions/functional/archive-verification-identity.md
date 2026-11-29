# DF-archive-verification-identity: an archive's verification state is part of its identity

**Decision (D68).** An archive capture's inventory holds its run, its manifest
digest and its native verification state, `verified` or `unsupported`. A keep
of the same tar under the same state is a repeat and reuses the earlier
record; a keep whose verifier now accepts what an earlier keep held as
`unsupported` appends a new, verified record. The earlier record stays as it
was. [§FS-keep.6](../../../requirements.md#6-native-archives) [§FS-append.3](../../../requirements.md#3-idempotency)

| Case | Outcome |
|---|---|
| `keep --archive T` with no verifier, then the same again | The second call is `noop` with the first record. |
| The same keep once a verifier accepts the digest | `held` with a new record whose `native` is `verified`. |
| The same tar copied under another name | A new record: the file name is part of the held tree. |

**Why.** Without it the only way to record a verification that became
possible later was to rename the file, so the record that says `verified`
depended on a name rather than on the evidence. The verdict is an observed
fact about the held bytes, not a time, so it belongs in the observation tuple
of [§DF-capture-identity](capture-identity.md#df-capture-identity-a-capture-is-recognized-by-a-time-free-identity).

**Cost.** One field in the archive inventory; no new option, error code or
row. A state that regresses also appends a record, which states what the
installed verifier could check at that keep.
