# AR-sources: one adapter per source, each reading only what its producer retains

`src/sources/` turns a source into inventories and event bodies for the
store. No adapter parses a transcript's turns: `served.rs` reads one field of
a reply line, the model that served it, and nothing else of any line
([§FS-sources.4](../../requirements.md#4-decoding-is-not-histors)). [§FS-sources](../../requirements.md#fs-sources-any-one-source-is-enough)

| File | Holds | Realizes |
|---|---|---|
| `scope.rs` | The capture declarations of a scope file: origins, repositories, custodians, links and witness, and the effective `histor.policy.v1` object. | [§FS-scope-file.3](../../requirements.md#3-keys) [§FS-scope-file.1](../../requirements.md#1-location-and-effect) |
| `capture.rs` | The one append of a keep or a begin: parts to one tree, the event body with its time-free identity, reuse of a repeat, which for a pull request is only of its newest observation. | [§FS-keep.4](../../requirements.md#4-one-call-one-record) [§FS-keep.9](../../requirements.md#9-the-capture-record) |
| `revisions.rs` | Git revisions as parts: role, review and `--supersedes`, the custodian base under `thin`, the bundle job, and the unheld observation under `warn`. | [§FS-revisions](../../requirements.md#fs-revisions-reviewed-produced-and-superseded-code-is-held) [§FS-keep.5](../../requirements.md#5-strictness) |
| `rhei.rs` | Root inventory, accounting, recorded prompts and configs, and native archives. | [§FS-workspace.1](../../requirements.md#1-what-a-rhei-root-keeps) [§FS-keep.6](../../requirements.md#6-native-archives) |
| `panta.rs` | A Panta member's own start records, the objects they name and its spawn records, from its project's `runtime/`, under `.panta/`. | [§FS-workspace.1](../../requirements.md#1-what-a-rhei-root-keeps) [§FS-sources.5](../../requirements.md#5-prompts) |
| `pinned.rs` | The files a live root's rows are read from: one gone before it is staged refuses, any other is omitted as `vanished`. | [§FS-workspace.3](../../requirements.md#3-loss) |
| `spawns.rs` | Agent spawn records reconciled against invocation records per attempt, a kill never answered and a `spawn` node with an `accounting` gap of its own. | [§FS-sources.5](../../requirements.md#5-prompts) |
| `native.rs` | The native verifier: looked up in `PATH` before anything is staged, then `rhei verify` on a private copy streamed through one buffer. | [§FS-keep.6](../../requirements.md#6-native-archives) [§FS-verify.2](../../requirements.md#2-what-it-checks) |
| `sessions.rs` | Accounting-named session blobs, located by their recorded path or by native id through the scope's session locators, and the per-locator counts of what is not enrolled. | [§FS-sources.3](../../requirements.md#3-sessions-in-phase-1) [§FS-scope-file.3](../../requirements.md#3-keys) [§FS-privacy.2](../../requirements.md#2-ownership-and-isolation) |
| `session_tree.rs` | The folder beside a session's transcript: whether a directory, a link or nothing stands there, and the walk that holds its tree as the session's own files, unreadable ones as omissions. | [§FS-sources.3](../../requirements.md#3-sessions-in-phase-1) [§DF-whole-session](../decisions/functional/whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it) |
| `served.rs` | The models that served a held Claude Code session, read from its transcript and its subagents' transcripts as `capture.rs` stages their bytes, as the session item's `served` rows. | [§FS-sources.8](../../requirements.md#8-served-models) |
| `subagents.rs` | The subagents a held session's directory shows but does not hold, a Claude Code subagent's metadata with no transcript beside it and a link where its subagents would be kept, as the reasons of its `accounting-transcripts` gap. | [§FS-sources.3](../../requirements.md#3-sessions-in-phase-1) |
| `unnamed.rs` | An agent invocation of a session-bearing harness that names no session: an `invocation` node with an `accounting-transcripts` gap. | [§FS-sources.3](../../requirements.md#3-sessions-in-phase-1) |
| `forge.rs` | Pull-request observations from `--from-json` or from `gh`. | [§FS-sources.6](../../requirements.md#6-forge) |
| `pull.rs` | A pull request's commits, its head and the range the checkout lists, each `part-of` it, or why the checkout could not list them. | [§FS-revisions.8](../../requirements.md#8-links-in-commits-and-pull-requests) |
| `ephor.rs` | Matter identity and retirement ledger entries. | [§FS-workspace.5](../../requirements.md#5-retirement) |
| `workspace.rs` | The disposal boundary: contained roots, uncommitted files, omissions and the stable-inventory check. | [§FS-workspace.2](../../requirements.md#2-disposal) |
