# DF-erasure-audit: an object's log shows its erasure

**Decision (D72).** `histor log object:<id>` lists the `erase-intent` and
`erase-complete` records whose erasure header names the object, as well as
the records that hold it. The header's `targets` is the whole closure, so a
container erased with its member lists the same two records.
[§FS-log.1](../../../requirements.md#1-selection)

**Why.** The erase records never reference the erased bytes as objects, so a
selection by objects alone answered an audit by object with the capture that
held it and nothing about its removal. The targets are already in every erase
record's header; reading them adds no option and no index.
