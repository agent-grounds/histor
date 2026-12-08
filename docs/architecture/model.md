# AR-model: identifiers, selectors, trees and policy, without I/O

`src/model/` holds pure types and their parsing and validation. It does no
I/O, so every rule in it is unit-testable.

| File | Holds | Realizes |
|---|---|---|
| `ids.rs` | Work, record, object, scope and git ids; percent-encoding; abbreviation matching against a supplied candidate set. | [§FS-identifiers.1](../../requirements.md#1-grammar) [§FS-identifiers.2](../../requirements.md#2-parsing) [§FS-identifiers.3](../../requirements.md#3-abbreviation) |
| `selectors.rs` | The selector grammar, forge-id rules, reader flags and the repository context a query needs. | [§FS-identifiers](../../requirements.md#fs-identifiers-selectors-name-every-entity-exactly-once) |
| `trees.rs` | Tree entries, their order and refusals, modes, kinds and omissions. | [§FS-objects.2](../../requirements.md#2-trees) [§FS-objects.3](../../requirements.md#3-omissions) |
| `policy.rs` | The scope file's typed form, its generic defaults, and the effective `histor.policy.v1` object derived from it. | [§FS-scope-file](../../requirements.md#fs-scope-file-one-owners-declarations) |
| `replica_table.rs` | The scope file's `[replica]` table: the absolute epoch directory, its pinned control verifier and the epoch the control must bind. | [§FS-scope-file.3](../../requirements.md#3-keys) |

Types convert to `serde_json::Value` for `store/canonical.rs` to serialize;
`model` never produces bytes itself.
