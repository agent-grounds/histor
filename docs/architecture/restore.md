# AR-restore: recovery trees and scope images

`src/restore/` writes only into a staging directory beside the destination and
publishes it with one no-replace rename. [§FS-restore](../../requirements.md#fs-restore-export-a-recovery-tree)

1. A recovery tree is planned in full, every name and byte count, before any
   byte is written; a refusal is found before staging. [§FS-restore.3](../../requirements.md#3-publication)
2. Bundles are materialized into `repo/<repo-key>/` only after their
   prerequisites verify against the supplied `--code-base`. [§FS-restore.5](../../requirements.md#5-missing-bytes)
3. A scope image copies the chain prefix and the objects it needs, omitting
   tombstoned bytes, into a fresh vault. [§FS-restore.6](../../requirements.md#6-scope-images)
4. The image of a replica epoch is a package: the vault, unchanged, beside an
   `epoch/` directory holding its control and checkpoint evidence, a sibling
   artifact copied byte for byte through the store's safe opener. Both are
   staged under one staging directory and published by the same one rename.
   [§FS-restore.6](../../requirements.md#6-scope-images)
5. `names.rs` alone names an observation's directory, from its target and
   nothing else: the encoded top-level directory, or past 255 bytes its start,
   `%~` and a hash of the target. The directory, every file, omitted and
   `deleted` row under it and the `workspaces` row all take the name from it,
   so they agree. [§FS-restore.2](../../requirements.md#2-layout)
