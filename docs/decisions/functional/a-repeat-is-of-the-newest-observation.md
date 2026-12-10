# DF-a-repeat-is-of-the-newest-observation: a keep repeats only the newest observation of each of its targets

**Decision.** A keep is a repeat, and answers `noop` with an earlier record,
only when that record is the newest of the chain that observes each of the
call's targets, a record observing a target when one of its `details.items`
rows names it, whatever its kind or status. A root, a disposal, a session or
an archive kept as A, then B, then A again appends A anew, so its newest
observation is A. The rule pull requests already followed
([§DF-pr-works-follow-the-newest-observation](pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one)) is every target's.
[§FS-keep.4](../../../requirements.md#4-one-call-one-record) [§FS-keep.9](../../../requirements.md#9-the-capture-record) [§FS-append.3](../../../requirements.md#3-idempotency)

| Case | Outcome |
|---|---|
| A root kept as A, then B, then A again | The third keep appends a record holding A; restore lays A out as `workspace/latest`. |
| A worktree disposed as A, then B, then A before it is deleted | The third disposal appends, and its receipt names A's new record. |
| A root kept as A, then A again | `noop` with the first record, as before. |
| `keep --all` holds two roots, then one of them alone, unchanged | `noop` with the `--all` record, as before. |
| An archive kept `unsupported`, `verified`, then `unsupported` | The third keep appends, as [§DF-archive-verification-identity](archive-verification-identity.md#df-archive-verification-identity-an-archives-verification-state-is-part-of-its-identity) says a regression does. |

**Why.** Readers answer from a target's newest observation: restore lays out
`workspace/latest` from it ([§FS-restore.2](../../../requirements.md#2-layout) item 2), and trace grades coverage
by it ([§DF-newest-coverage](newest-coverage.md#df-newest-coverage-the-newest-observation-is-the-coverage)). A repeat matched any earlier record with the
same identity, so A after B answered `noop` with A's first record and B
stayed the newest: a worktree deleted on that receipt restored as B, and
trace reported B's object present while the root held A. A's bytes were
held, but under an observation no reader takes as the latest, and the
receipt that licensed the deletion named it. Time alone still never makes a
new observation ([§FS-append.3](../../../requirements.md#3-idempotency)): an unchanged target keeps answering `noop`.

**Cost.** A keep walks the chain back only until the first record observing
one of its targets, never further than before. A target observed in turn
under two identities appends at each change, even with its bytes unchanged,
since each is what that keep observed: a root one call keeps with `--work`
and the next, `keep --all`, without one, or a commit kept under one role and
then another. Such a pair of keeps, repeated, adds two records a round where
it added none.

**Alternatives.** Pointing the readers at the newest record whose identity
matches, rather than appending, was rejected: the chain would no longer say
which observation came last, and every reader would need the rule. Keeping
the rule to pull requests alone left every other target's restored latest
and coverage at an observation its source had moved past.
