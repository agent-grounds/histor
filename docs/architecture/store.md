# AR-store: the vault, its chain and its one byte form

`src/store/` is the only code that writes inside a vault. [§FS-vault](../../requirements.md#fs-vault-a-directory-readable-in-ten-years-without-histor)

| File | Holds | Realizes |
|---|---|---|
| `vault.rs` | Vault paths, `VAULT_FORMAT`, create and open, mode 0700, `--store` and scope-name resolution. | [§FS-vault.1](../../requirements.md#1-layout) |
| `canonical.rs` | The hand-written canonical serializer and the canonicality check on read, decimal-string and time formatting. | [§FS-canonical-json](../../requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes) |
| `objects.rs` | Hashing, staging in `tmp/`, zstd frames, fsync of files and directories, reading with hash check. | [§FS-objects.1](../../requirements.md#1-objects) |
| `records.rs` | The record shape, kinds, genesis, event bodies, the erasure header, and shape validation. | [§FS-records](../../requirements.md#fs-records-the-immutable-chain) |
| `chain.rs` | `HEAD`, walking parents, the durable append and idempotent reuse. | [§FS-append](../../requirements.md#fs-append-the-durable-append) |
| `lock.rs` | The advisory exclusive lock on `lock`, waited for, never stolen. | [§FS-append.2](../../requirements.md#2-crashes) |
| `index.rs` | `refs/work/` and `index/`, derived only, and their rebuild. | [§FS-reindex](../../requirements.md#fs-reindex-rebuild-what-is-derived) |
| `erasure.rs` | The containment closure, intent, deletion and completion. | [§FS-erase.2](../../requirements.md#2-sequence) |

1. Every append goes through one function in `chain.rs`, which takes the lock
   and performs [§FS-append.1](../../requirements.md#1-order)'s steps in order; no other code writes `HEAD`.
2. Every byte histor hashes or prints as JSON goes through `canonical.rs`.
3. Readers do not take the lock: they read `HEAD`, which is replaced
   atomically, and follow parents.
