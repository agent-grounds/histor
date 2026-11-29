# Roadmap

Milestones are declared here as `# RM-slug: …`. Scope is earned
([§GRUND-histor.4](grund.md#4-experimental)): phase 2 waits until phase 1's record has been useful to a
person.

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
and encrypted per-scope replication. [§FS-privacy.1](../requirements.md#1-no-daemon-before-confinement)

A later rhei renderer that consumes a retained pre-spawn envelope would make
level-2 rerendering possible ([§FS-restore.4](../requirements.md#4-three-levels)); histor would keep that envelope,
not render.
