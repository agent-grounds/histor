# Architectural spec

Internals — *how* this project is built. One file per spec; each H1 declares an `AR-<slug>` ID and the body is its contract. Citations from elsewhere in the tree (`§AR-<slug>.<section>`) resolve into these files.

An architectural spec may live inline in the class- or module-level doc-comment of the file it describes. Link its bare ID canonically from this index to enroll it here without a stub; `grund fmt --cross-refs --write` derives that link. A one-line stub whose H1 is `# AR-<slug>: [<path>](<path>)` remains valid when a separate Markdown pointer is useful. `grund <ID>` resolves the source declaration either way.

By convention every declaration under this directory is linked from this README, and `grund check` verifies it: each ID appears here once, as a full Markdown link that `grund fmt --write` writes and keeps current. A canonical bare-ID link to an inline source declaration outside this directory additionally enrolls that declaration here, with no stub file. Extra prose, recommended reading order, and conceptual groupings are welcome around the link set.

| ID | Subject |
|---|---|
| [§AR-crate](crate.md#ar-crate-one-binary-crate-laid-out-so-each-build-task-owns-its-files) | One binary crate, its dependencies, layout and task ownership |
| [§AR-cli](cli.md#ar-cli-mainrs-dispatches-each-verb-is-one-file) | `main.rs` dispatch and one file per verb |
| [§AR-store](store.md#ar-store-the-vault-its-chain-and-its-one-byte-form) | The vault, the chain and canonical JSON |
| [§AR-model](model.md#ar-model-identifiers-selectors-trees-and-policy-without-io) | Ids, selectors, trees and policy, without I/O |
| [§AR-git](git.md#ar-git-git-through-its-command-line-never-into-the-source) | Git through its command line; revisions, bundles, blame |
| [§AR-sources](sources.md#ar-sources-one-adapter-per-source-each-reading-only-what-its-producer-retains) | One adapter per source |
| [§AR-trace](trace.md#ar-trace-the-walk-and-the-projections-of-its-answer) | The walk and its projections |
| [§AR-restore](restore.md#ar-restore-recovery-trees-and-scope-images) | Recovery trees and scope images |
| [§AR-witness](witness.md#ar-witness-checkpoints-are-compared-locally-and-published-outward) | Checkpoints compared and published |
| [§AR-replica](replica.md#ar-replica-the-replicas-two-sides-built-on-the-stores-one-append-path) | The replica's receiver and sender |

This index is navigational — citations should target the spec ID directly, never this file.
