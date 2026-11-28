# AR-restore: recovery trees and scope images

`src/restore/` writes only into a staging directory beside the destination and
publishes it with one no-replace rename. [§FS-restore](../../requirements.md#fs-restore-export-a-recovery-tree)

1. A recovery tree is planned in full, every name and byte count, before any
   byte is written; a refusal is found before staging. [§FS-restore.3](../../requirements.md#3-publication)
2. Bundles are materialized into `repo/<repo-key>/` only after their
   prerequisites verify against the supplied `--code-base`. [§FS-restore.5](../../requirements.md#5-missing-bytes)
3. A scope image copies the chain prefix and the objects it needs, omitting
   tombstoned bytes, into a fresh vault. [§FS-restore.6](../../requirements.md#6-scope-images)
