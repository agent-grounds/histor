# AR-store: the vault, its chain and its one byte form

`src/store/` is the only code that writes inside a vault. [§FS-vault](../../requirements.md#fs-vault-a-directory-readable-in-ten-years-without-histor)

| File | Holds | Realizes |
|---|---|---|
| `vault.rs` | Vault paths, `VAULT_FORMAT`, create and open, mode 0700, `--store` and scope-name resolution; a replica epoch's path, named by the full scope id, and its creation with its explicit modes. | [§FS-vault.1](../../requirements.md#1-layout) |
| `canonical.rs` | The hand-written canonical serializer and the canonicality check on read, decimal-string and time formatting. | [§FS-canonical-json](../../requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes) |
| `objects.rs` | Hashing, staging in `tmp/`, zstd frames, fsync of files and directories, reading with hash check. | [§FS-objects.1](../../requirements.md#1-objects) |
| `checked.rs` | An object read for a caller that keeps what it reads, its bytes checked in the one pass that yields them; its bounded form, the decoder the sender reads an origin's frames through. | [§FS-append.1](../../requirements.md#1-order) [§FS-verify.2](../../requirements.md#2-what-it-checks) [§FS-replica.9](../../requirements.md#9-the-sender) |
| `records.rs` | The record shape, kinds, genesis, event bodies, the erasure header, and shape validation. | [§FS-records](../../requirements.md#fs-records-the-immutable-chain) |
| `chain.rs` | `HEAD`, walking parents, the durable append and idempotent reuse. | [§FS-append](../../requirements.md#fs-append-the-durable-append) |
| `lock.rs` | The advisory exclusive lock on `lock`, waited for, never stolen; admission, repair and a replica epoch's genesis wait for it within a bound. | [§FS-append.2](../../requirements.md#2-crashes) [§FS-replica.13](../../requirements.md#13-limits-and-suspension) |
| `index.rs` | `refs/work/` and `index/`, derived only, and their rebuild. | [§FS-reindex](../../requirements.md#fs-reindex-rebuild-what-is-derived) |
| `erasure.rs` | The containment closure, intent, deletion and completion, and an intent's `targets_digest`. | [§FS-erase.2](../../requirements.md#2-sequence) [§FS-replica.10](../../requirements.md#10-erasure-at-home) |
| `confirm.rs` | The deletion `erase-confirm` makes in a replica epoch, with the completion's loop. | [§FS-replica.10](../../requirements.md#10-erasure-at-home) |
| `admit.rs` | Validation of a foreign unit: id, canonical bytes, scope, fast-forward, coverage and tree closure, each record held once; an epoch's vault made at its first commit, and only what that commit made removed when it is refused. | [§FS-replica.6](../../requirements.md#6-admission) |
| `closure.rs` | Tree closure: each tree a unit's records name read one entry at a time, each entry at most 64 KiB, and refused at the first entry outside the record's `objects`. | [§FS-replica.6](../../requirements.md#6-admission) |
| `view.rs` | A session's view of one epoch vault, which admission checks a unit against: built once from `HEAD`, or the genesis the pinned id derives while the vault does not exist, extended per unit, rechecked under the lock, and keeping, within a bound, the entries of each tree closure has read. | [§FS-replica.6](../../requirements.md#6-admission) |
| `kinds.rs` | Each record kind's policy rule and the erasure links: the part that needs no pin, which verify enforces, and at admission the pin. | [§FS-verify.2](../../requirements.md#2-what-it-checks) [§FS-replica.6](../../requirements.md#6-admission) |
| `safe.rs` | The safe opener: `O_NOFOLLOW`, `O_NONBLOCK`, `fstat` checks and capped reads. | [§FS-replica.9](../../requirements.md#9-the-sender) |
| `repair.rs` | Repair of a missing or corrupt held object in place. | [§FS-replica.8](../../requirements.md#8-repair) |
| `withheld.rs` | `Withheld`, an epoch's verified carried set, folded into the erasures every reader uses. | [§FS-replica.11](../../requirements.md#11-recovery-epochs-and-control-records) |

1. Every append goes through one function in `chain.rs`, which takes the lock
   and performs [§FS-append.1](../../requirements.md#1-order)'s steps in order; no other code writes `HEAD`.
2. Every byte histor hashes or prints as JSON goes through `canonical.rs`.
3. Readers do not take the lock: they read `HEAD`, which is replaced
   atomically, and follow parents.
4. Foreign admission is a second entry into the one append path:
   `chain::admit`, beside `append`, takes the lock within a bound and checks
   the unit against a view built once per session. Both call one private
   commit helper that publishes the objects, then the records in `seq` order,
   then `HEAD` last, so the order of [§FS-append.1](../../requirements.md#1-order) is written once and only
   `chain.rs` moves `HEAD`. `repair::repair_objects` publishes a re-staged
   replacement for a missing or corrupt held object under the same bounded
   lock, appends no record, and refuses an erased or carried id first.
   `confirm::delete_targets` deletes one intent's targets from a replica epoch
   under that bounded lock, with the loop the completion of a local erasure
   deletes with, and appends no record either.
