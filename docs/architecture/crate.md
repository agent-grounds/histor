# AR-crate: one binary crate, laid out so each build task owns its files

Histor is one binary crate, `histor`, edition 2021, with `Cargo.toml` at the
repository root. It realizes [§FS-cli](../../requirements.md#fs-cli-thirteen-verbs-four-global-options-five-exit-codes) and everything the verbs cite.

## 1. Dependencies

1. `clap` (derive) parses the command line.
2. `sha2` computes every SHA-256. [§FS-objects.1](../../requirements.md#1-objects)
3. `zstd` writes and reads the one-frame objects. [§FS-objects.1](../../requirements.md#1-objects)
4. `serde_json` parses JSON into values; it never writes bytes histor hashes
   or prints. A hand-written serializer in `src/store/canonical.rs` does.
   [§FS-canonical-json](../../requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes)
5. `toml` parses the scope file. [§FS-scope-file](../../requirements.md#fs-scope-file-one-owners-declarations)
6. `libc` only for forwarding signals to `begin`'s child. [§FS-begin.4](../../requirements.md#4-exec)

Git is reached only through the `git` command line ([§AR-git](git.md#ar-git-git-through-its-command-line-never-into-the-source)). Locking uses
`std::fs::File::lock`, randomness reads `/dev/urandom`, and UTC times are
formatted by hand. Any further crate is an architectural decision recorded
under `docs/decisions/architectural` first.

## 2. Layout

```text
Cargo.toml
src/main.rs              clap dispatch only
src/cli/mod.rs           global options, exit codes, envelopes
src/cli/<verb>.rs        one file per verb, twelve in all
src/store/               vault, objects, records, chain, lock, canonical JSON, index, erasure
src/model/               ids, selectors, trees, policy
src/git/                 the git CLI wrapper, revisions, bundles, blame
src/sources/             rhei, sessions, forge, ephor, workspace
src/trace/               the walk and its projections
src/restore/             recovery trees and scope images
src/witness/             checkpoints: compare and publish
tests/                   integration tests; tests/phase1 is the acceptance runner
```

Each directory's contract is its own point: [§AR-cli](cli.md#ar-cli-mainrs-dispatches-each-verb-is-one-file), [§AR-store](store.md#ar-store-the-vault-its-chain-and-its-one-byte-form), [§AR-model](model.md#ar-model-identifiers-selectors-trees-and-policy-without-io),
[§AR-git](git.md#ar-git-git-through-its-command-line-never-into-the-source), [§AR-sources](sources.md#ar-sources-one-adapter-per-source-each-reading-only-what-its-producer-retains), [§AR-trace](trace.md#ar-trace-the-walk-and-the-projections-of-its-answer), [§AR-restore](restore.md#ar-restore-recovery-trees-and-scope-images) and [§AR-witness](witness.md#ar-witness-checkpoints-are-compared-locally-and-published-outward).

## 3. Dependency direction

`model` depends on nothing in the crate and does no I/O. `store` and `git`
depend on `model`. `sources` depends on `store`, `git` and `model`. `trace`,
`restore` and `witness` depend on `store`, `git`, `model` and, for `trace`,
`sources`' row types. `cli` may use everything. Nothing depends on `cli`, and
`main.rs` depends only on `cli`.

## 4. Who builds what

| Task | Owns |
|---|---|
| T2 Core | `Cargo.toml`, `src/main.rs`, `src/cli/mod.rs`, all twelve `src/cli/<verb>.rs` argument structs, `init`, `log`, `show`, `verify` and `reindex` bodies, `src/model/`, `src/store/` except `erasure.rs`, `src/git/cli.rs`, `src/witness/checkpoint.rs` |
| T3 Capture | `keep`, `begin` and `hook` bodies, `src/git/revision.rs`, `src/git/bundle.rs`, `src/sources/`, `src/witness/publish.rs` |
| T4 Query and recovery | `trace`, `link`, `restore` and `erase` bodies, `src/trace/`, `src/restore/`, `src/git/blame.rs`, `src/git/bundle_header.rs`, `src/store/erasure.rs` |
| T5 Acceptance | `tests/phase1/`, `fixtures/phase1/`, the CI cargo job |

T2 lands every verb's file with its complete `clap` arguments from its FS
point and a stub `run` that fails with `not_implemented` ([§FS-cli.6](../../requirements.md#6-error-codes)), so T3
and T4 fill bodies without touching a shared file. A change that must cross
this table names the other task's file in its pull request.
