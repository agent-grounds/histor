# DF-hash-named-restore: restored files are named by their own hashes

**Decision (D07).** A recovery tree names every exported archive, prompt,
config, transcript and bundle by the SHA-256 of its bytes with the native
extension, keeps each observation under its record hash, writes
`workspace/latest/` only when one coherent latest exists, and publishes by
staging into a sibling and renaming without replacement. [§FS-restore.2](../../../requirements.md#2-layout)
[§FS-restore.3](../../../requirements.md#3-publication)

**Why.** Self-checking names: `sha256sum` checks every file against its own
name, years later, without histor. A blended latest would claim a coherence
the sources never had, and a no-replace publish never overwrites what someone
put at the destination meanwhile.
