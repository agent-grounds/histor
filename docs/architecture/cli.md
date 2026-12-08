# AR-cli: main.rs dispatches, each verb is one file

## 1. main.rs

`src/main.rs` declares the modules, parses the arguments with `clap` and calls
the selected verb's `run`. It holds no behavior. It maps the returned outcome
to the process exit code. [§FS-cli.4](../../requirements.md#4-exit-codes)

## 2. src/cli/mod.rs

The shared surface every verb uses:

1. the global options `--scope`, `--store`, `--offline`, `--format` and
   `--json`, and the format conflict rules; [§FS-cli.2](../../requirements.md#2-global-options)
2. the authorized-scope view from `HISTOR_SCOPES`; [§FS-cli.3](../../requirements.md#3-which-scopes-a-call-may-see)
3. the outcome type: an exit code, an optional stdout document and an optional
   `histor.error.v1`, with the rule that a changed store always prints its
   result; [§FS-cli.5](../../requirements.md#5-the-store-is-never-silent-about-a-change)
4. the text rendering of envelopes and the error codes. [§FS-output](../../requirements.md#fs-output-one-text-form-and-four-json-envelopes) [§FS-cli.6](../../requirements.md#6-error-codes)

## 3. src/cli/<verb>.rs

One file per verb: `init.rs`, `begin.rs`, `keep.rs`, `link.rs`, `trace.rs`,
`log.rs`, `show.rs`, `restore.rs`, `verify.rs`, `erase.rs`, `reindex.rs`,
`hook.rs` and `replica.rs`. Each holds the verb's `clap` `Args`, which match its FS point
option for option, and `run(&Global, Args) -> Outcome`. A verb file
validates its arguments and orchestrates; the work happens in the modules of
[§AR-crate.2](crate.md#2-layout). The forms of `keep` are subcommand-free flag sets, and those of
`hook` and `replica` subcommands, exactly as [§FS-keep.1](../../requirements.md#1-forms), [§FS-hook](../../requirements.md#fs-hook-commit-trailers-and-pre-push-custody) and
[§FS-replica.1](../../requirements.md#1-roles-and-forms) write them.

`src/cli/capture.rs` is what `keep`, `begin` and `hook` share: the one scope
a write lands in, resolved by which declarations own the target, and the
append of a call's parts as one capture or one durable loss. [§FS-cli.3](../../requirements.md#3-which-scopes-a-call-may-see)
[§FS-scope-file.5](../../requirements.md#5-ownership) [§FS-workspace.3](../../requirements.md#3-loss)

`src/cli/replica_epoch.rs` is what every reader of a replica epoch shares:
the scope file's `[replica]` control read once through the safe opener,
verified as a private copy with its pinned verifier in the reader's
environment, and bound to the scope file's scope and epoch, and its carried
set handed to the store before any read; for a scope image, the rest of the
epoch package. [§FS-replica.11](../../requirements.md#11-recovery-epochs-and-control-records)
[§FS-restore.6](../../requirements.md#6-scope-images)

`src/cli/verify_objects.rs` holds the object and erasure checks `verify.rs`
orchestrates: presence and hash, trees, bundle dependencies, native archives
and erasures. Only an object whose check passed is read on, as
`src/cli/verify_reads.rs` reads it: through one buffer and in one pass that
checks it again, a read that then fails refusing verify; a tree or a body is
held as the JSON it parses into, an archive or a bundle never. [§FS-verify.2](../../requirements.md#2-what-it-checks)
