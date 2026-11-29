# DF-oldest-holder: a revision the walk reaches is held by the oldest record that holds it

**Decision.** Every revision of the component reaches the oldest record of
the cut that holds it: one with a top-level tree directory for it, or with a
held item that lists it in `carries`. That record's entry for the item is
part of the answer, so trace lists its bundle as an artifact and restore
exports it. The component does not grow from that record, and a later record
that also carries the revision is not reached by it. A landed commit that a
pull-request observation only names is therefore held once the base branch
is kept after the merge, even when the branch moved on before that keep.
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) [§FS-restore.5](../../../requirements.md#5-missing-bytes) [§FS-restore.7](../../../requirements.md#7-the-recovery-check)

**Why.** The spec told the caller to keep the base branch after the merge so
that `LANDED` is in `repo/`. A keep of `main` only names its tip, though, and
carried commits matched the query's own git ids and nothing else. As soon as
`main` had moved past the merge commit, which is the usual case, the bundle
that held the commit was never reached from the pull request. Restore then
reported `code_unheld` for bytes the vault held, and `restore git:<oid>` of
the same commit exported them. Taking the oldest holder keeps the answer
bounded. Every later self-contained bundle carries the whole history, and
reaching all of them would grow every older answer with each keep. The
oldest holder of a commit never changes once it is in the chain, so a later
cut keeps the same holder and adds no window in which the commit is unheld.

**Alternatives.** Matching carriage against every revision of the component
would reach every later self-contained bundle, which
[§DF-bundle-carries](bundle-carries.md#df-bundle-carries-a-bundle-holds-every-commit-it-carries) rejects. Resolving the holder in restore
alone would leave trace and restore disagreeing about what the walk reaches,
against [§FS-restore.1](../../../requirements.md#1-forms) item 3. Taking the newest holder would change the
answer each time the base branch is kept again. Dropping the remedy and
calling the commit unheld would contradict
[§DF-held-is-an-answer](held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer), since the bytes are held.
