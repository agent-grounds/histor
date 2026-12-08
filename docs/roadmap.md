# Roadmap

Milestones are declared here as `# RM-slug: …`. Scope is earned
([§GRUND-histor.4](grund.md#4-experimental)): phase 2 waits until phase 1's record has been useful to a
person. [§RM-home](roadmap.md#rm-home-one-checked-custody-copy-at-home-before-phase-2) is not earned scope but a custody exception the owner ruled,
recorded in [§GRUND-histor.4](grund.md#4-experimental).

# RM-phase-1: the smallest record that answers how a pull request was made

Phase 1 delivers what [§FS-acceptance.1](../requirements.md#1-phase-1-delivers) lists and stops at what
[§FS-acceptance.2](../requirements.md#2-phase-1-does-not-deliver) leaves out. The spec layer (requirements, architecture and
the functional decisions) comes first; the code follows in four tasks on the
layout of [§AR-crate.4](architecture/crate.md#4-who-builds-what).

## 1. Core

The crate skeleton with all twelve verb files, canonical JSON, the object
store, the record chain, the durable append and the lock; `init`, `log`,
`show`, `verify` and `reindex`. [§FS-canonical-json](../requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes) [§FS-vault](../requirements.md#fs-vault-a-directory-readable-in-ten-years-without-histor) [§FS-objects](../requirements.md#fs-objects-exact-bytes-and-the-trees-that-list-them)
[§FS-records](../requirements.md#fs-records-the-immutable-chain) [§FS-append](../requirements.md#fs-append-the-durable-append) [§FS-init](../requirements.md#fs-init-create-a-scope-and-its-vault) [§FS-log](../requirements.md#fs-log-the-records-newest-first) [§FS-show](../requirements.md#fs-show-one-record-object-or-entity) [§FS-verify](../requirements.md#fs-verify-check-a-vault-locally) [§FS-reindex](../requirements.md#fs-reindex-rebuild-what-is-derived)

## 2. Capture

`keep` in every form — rhei inventories, git revisions with bundles, sessions,
`--archive`, `--all`, `--dispose`, `--allow-loss` and `--supersedes` — plus
`begin` and `hook`. Depends on 1. [§FS-keep](../requirements.md#fs-keep-hold-targets-durably) [§FS-revisions](../requirements.md#fs-revisions-reviewed-produced-and-superseded-code-is-held) [§FS-workspace](../requirements.md#fs-workspace-a-workspace-is-deleted-only-after-its-custody)
[§FS-begin](../requirements.md#fs-begin-bind-a-work-to-a-launch) [§FS-hook](../requirements.md#fs-hook-commit-trailers-and-pre-push-custody)

## 3. Query and recovery

`trace` in text, JSON and PR form, `link`, `restore` and `erase`. Depends on
1, and runs beside 2. [§FS-trace](../requirements.md#fs-trace-walk-back-from-anything-to-how-it-was-made) [§FS-link](../requirements.md#fs-link-declare-a-missing-association) [§FS-restore](../requirements.md#fs-restore-export-a-recovery-tree) [§FS-erase](../requirements.md#fs-erase-container-aware-erasure-with-a-tombstone)

## 4. Acceptance

The isolated `tests/phase1` runner with synthetic fixtures only, and the CI
job that runs `cargo fmt --check`, `cargo clippy --all-targets -D warnings`
and `cargo test`. Depends on 2 and 3. [§FS-acceptance](../requirements.md#fs-acceptance-phase-1-and-its-offline-proof)

The opt-in calls from a fleet's scripts, and moving that fleet to a rhei that
records fixed prompts, happen in the fleet's own repository once 2 has landed.

# RM-home: one checked custody copy at home, before phase 2

RM-home is custody of what phase 1 keeps: a copy of each enrolled scope at
home, received per connection by `histor replica receive` under the five
conditions of [§FS-privacy.3](../requirements.md#3-what-histor-never-takes). The gate of [§GRUND-histor.4](grund.md#4-experimental), that phase 1's
record has been useful to a person at least once, is not shown met. RM-home
proceeds as a custody exception on the owner's rulings 47 and 48, recorded in
the hardware repository, the owner's private record of the home's hardware
and its deployment, because a session's transcript vanishes after 30
days: on 2026-12-07, 1,068 of 1,541 sessions' transcripts were already gone,
by the owner's deployment record of that day. [§DF-home-copy](decisions/functional/home-copy.md#df-home-copy-one-checked-custody-copy-at-home-before-confinement)

`replica` is the thirteenth verb, while [§RM-phase-1.1](roadmap.md#1-core) and [§FS-acceptance.1](../requirements.md#1-phase-1-delivers)
keep twelve as the record of what phase 1 delivered. RM-home reorders nothing
in items 1 to 3 of [§RM-phase-2](roadmap.md#rm-phase-2-after-phase-1-in-this-order), and it recovers nothing that expired before
capture: home keeps only what an origin vault already holds. Its items run in
this order.

## 1. Spec

Every histor text change, and its grounding, before any replica code: the
privacy rule and its decision, this milestone, and the replica's contract.
[§FS-privacy.3](../requirements.md#3-what-histor-never-takes) [§FS-replica](../requirements.md#fs-replica-custody-copies-at-an-enrolled-home) [§DF-replica-verb](decisions/functional/replica-verb.md#df-replica-verb-replica-is-a-thirteenth-verb-in-the-one-binary)

## 2. Verify fixes

Verify's own costs and gaps, which the host's daily audit depends on and the
replica does not: streaming reads, the native verifier looked up before any
copy is staged, erased bytes still present, the kind rules a record's policy
must follow, and a full quota read as `disk_full`. Depends on 1.
[§FS-verify](../requirements.md#fs-verify-check-a-vault-locally)

## 3. Codec and admission

The store's entry for foreign admission beside the one durable append, the
`replica` verb, its frame codec, enrollment, and the receiver's admission of
bounded units. Depends on 1. [§FS-append.1](../requirements.md#1-order) [§FS-replica.2](../requirements.md#2-enrollment) [§FS-replica.4](../requirements.md#4-protocol)
[§FS-replica.6](../requirements.md#6-admission) [§FS-replica.7](../requirements.md#7-ledger) [§FS-replica.8](../requirements.md#8-repair)

## 4. Sender and receiver with safe access

The sender engine, its hold and its observations, and the receiver's limits.
The discipline by which the sender opens origin files is a gate before
cutover, not a residual. Depends on 3. [§FS-replica.9](../requirements.md#9-the-sender) [§FS-replica.13](../requirements.md#13-limits-and-suspension)

## 5. Authenticated erasure and epoch recovery

Host-signed acknowledgements of live removal, the owner's confirmed deletion
at home, and recovery epochs with their carried set through verify, restore
and handoff. Depends on 3 and 4. [§FS-replica.10](../requirements.md#10-erasure-at-home) [§FS-replica.11](../requirements.md#11-recovery-epochs-and-control-records)

## 6. Isolated synthetic proof

The replica's own offline proof, between two histor processes over a pipe
pair inside the acceptance isolation. Depends on 3 to 5. [§FS-acceptance.7](../requirements.md#7-the-replicas-proof)

## 7. Deployment, outside this repository

Deployed disabled, then a canary; then an independent checkpoint, audit,
recovery and reach canary; then an attended migration with a comparison
against the rsync archive. The archive is retired last, only after
independent custody and audit evidence and resolved differences. Depends on 6.
[§FS-replica.12](../requirements.md#12-outside-evidence)

## 8. Worker pull

Home pulling the vault of a worker, a machine apart from the owner's own that
runs agents for the owner and keeps its own origin vault, as its own slice
after the first machine's migration. Until it lands, a worker's vault is its
only copy. Depends on 7.

## 9. Capture, backfill and record-growth fixes

In parallel with every item above, under per-scope capacity gates: the
replica is not gated on them, and a scope does not cross its admitted bounds
until the bound or capture changes and is tested.

# RM-phase-2: after phase 1, in this order

## 1. Broader integration and enrolled backfill

Enrolled capture of what still survives — live roots and retained archives —
by ordinary `keep`. [§DF-no-backfill](decisions/functional/no-backfill.md#df-no-backfill-old-work-is-captured-like-new-work)

Branch facts beyond the refs a revision was observed under, such as which
branches contain it. [§DF-observed-refs](decisions/functional/observed-refs.md#df-observed-refs-a-revision-records-the-refs-it-was-observed-under)

## 2. Automatic ephor retirement intake

Following enrolled retirement entries, moved roots and named required
leftovers automatically. [§DF-retirement-in-phase-2](decisions/functional/retirement-in-phase-2.md#df-retirement-in-phase-2-retirement-archive-intake-waits-for-phase-2)

## 3. Enrolled interactive capture

Interactive sessions decoded through `praktor events`, under enrollment.
[§FS-sources.4](../requirements.md#4-decoding-is-not-histors)

## 4. After confinement

Only after confinement: the scoped socket service, real mail through akoe,
and encrypted per-scope replication. Sealing per organization, agent and
worker home reads, and cross-scope agent queries wait with them. Confinement
enables nothing by itself: closing agent-grounds/agent-grounds#14 starts none
of them, and each still needs its own approved design and checks.
[§FS-privacy.1](../requirements.md#1-no-daemon-before-confinement) [§FS-privacy.3](../requirements.md#3-what-histor-never-takes)

A later rhei renderer that consumes a retained pre-spawn envelope would make
level-2 rerendering possible ([§FS-restore.4](../requirements.md#4-three-levels)); histor would keep that envelope,
not render.
