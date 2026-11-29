# DF-restore-path-b64: a restored file keeps its own row, whatever its name

**Decision.** A `manifest.json` file row names its recovery-tree path as the
tree does ([§FS-objects.2](../../../requirements.md#2-trees)): `path` when the bytes are valid UTF-8, otherwise
`path_b64`, their unpadded standard base64. Rows are ordered by those raw
bytes, so every exported file keeps its own row.
[§FS-restore.2](../../../requirements.md#2-layout)

**Why.** A file name is bytes, and restore writes those bytes back. Naming the
row by a lossy UTF-8 rendering folded two names that differ only in invalid
bytes into one `U+FFFD` row, leaving an exported file in no row and the
manifest unable to say where a file came from. Reusing the convention trees,
omissions and `original_path` already follow adds no new shape; refusing such
names instead would drop bytes histor holds and can restore exactly.
