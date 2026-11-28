# AR-sources: one adapter per source, each reading only what its producer retains

`src/sources/` turns a source into inventories and event bodies for the
store. No adapter parses a transcript's turns. [§FS-sources](../../requirements.md#fs-sources-any-one-source-is-enough)

| File | Holds | Realizes |
|---|---|---|
| `rhei.rs` | Root inventory, accounting, recorded prompts and configs, native archives and the call to `rhei verify`. | [§FS-workspace.1](../../requirements.md#1-what-a-rhei-root-keeps) [§FS-keep.6](../../requirements.md#6-native-archives) |
| `sessions.rs` | Accounting-named session blobs and the per-locator counts of what is not enrolled. | [§FS-sources.3](../../requirements.md#3-sessions-in-phase-1) [§FS-privacy.2](../../requirements.md#2-ownership-and-isolation) |
| `forge.rs` | Pull-request observations from `--from-json` or from `gh`. | [§FS-sources.6](../../requirements.md#6-forge) |
| `ephor.rs` | Matter identity and retirement ledger entries. | [§FS-workspace.5](../../requirements.md#5-retirement) |
| `workspace.rs` | The disposal boundary: contained roots, uncommitted files, omissions and the stable-inventory check. | [§FS-workspace.2](../../requirements.md#2-disposal) |
