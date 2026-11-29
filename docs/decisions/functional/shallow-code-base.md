# DF-shallow-code-base: a shallow code base supplies the bases it holds

**Decision.** A `--code-base` that is a shallow clone supplies every bundle
base it holds, the way a full clone does. Restore fetches the base into
`repo/<repo-key>/` with `git fetch --update-shallow`, so the restored
repository is shallow at that base and records so in git's own `shallow`
file. A base the shallow clone does not hold is missing, as from any code
base. [§FS-restore.5](../../../requirements.md#5-missing-bytes)

**Why.** Verify grades a base present when the code base holds its commit
([§FS-verify.2](../../../requirements.md#2-what-it-checks) item 3), and a shallow clone of the custodian holds its
tip. A plain fetch from a shallow repository fetches the objects but refuses
the ref ("shallow roots are not allowed to be updated"), so the base stayed
unconnected and restore failed with `io_failed` even under `--allow-partial`,
while verify with the same code base answered `ok`. Following git keeps the
surface small: the bundle's prerequisites are the base commits only, so the
history below them is not needed to unbundle, and the restored repository
says plainly, as git does, where its history stops.
