# AR-sources: one adapter per source, each reading only what its producer retains

`src/sources/` turns a source into inventories and event bodies for the
store. No adapter parses a transcript's turns. [§FS-sources](../../requirements.md#fs-sources-any-one-source-is-enough)

| File | Holds | Realizes |
|---|---|---|
| `scope.rs` | The capture declarations of a scope file: origins, repositories, custodians, links and witness, and the effective `histor.policy.v1` object. | [§FS-scope-file.3](../../requirements.md#3-keys) [§FS-scope-file.1](../../requirements.md#1-location-and-effect) |
| `capture.rs` | The one append of a keep or a begin: parts to one tree, the event body with its time-free identity, reuse of a repeat. | [§FS-keep.4](../../requirements.md#4-one-call-one-record) [§FS-keep.9](../../requirements.md#9-the-capture-record) |
| `rhei.rs` | Root inventory, accounting, recorded prompts and configs, native archives and the call to `rhei verify`. | [§FS-workspace.1](../../requirements.md#1-what-a-rhei-root-keeps) [§FS-keep.6](../../requirements.md#6-native-archives) |
| `sessions.rs` | Accounting-named session blobs and the per-locator counts of what is not enrolled. | [§FS-sources.3](../../requirements.md#3-sessions-in-phase-1) [§FS-privacy.2](../../requirements.md#2-ownership-and-isolation) |
| `forge.rs` | Pull-request observations from `--from-json` or from `gh`. | [§FS-sources.6](../../requirements.md#6-forge) |
| `ephor.rs` | Matter identity and retirement ledger entries. | [§FS-workspace.5](../../requirements.md#5-retirement) |
| `workspace.rs` | The disposal boundary: contained roots, uncommitted files, omissions and the stable-inventory check. | [§FS-workspace.2](../../requirements.md#2-disposal) |
