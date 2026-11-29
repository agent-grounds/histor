# DF-workspace-selector: a disposal's workspace target is a selector

**Decision (D30).** The `workspace:` target a disposal prints for its
uncommitted files is a selector: the canonical boundary path, absolute, as one
percent-encoded component. It names no node; it resolves to that workspace's
captures, every record whose items name it, and trace and restore answer from
them, as they answer from the disposal's receipt record. Link refuses it, as
it refuses a record or an object, and show refuses it as it refuses a line,
pointing to trace and restore ([§DF-artifact-paths](artifact-paths.md#df-artifact-paths-an-artifact-row-names-its-path-held-or-not)). [§FS-identifiers.1](../../../requirements.md#1-grammar)

**Why.** A receipt that prints a handle the reader cannot query leaves the
caller to guess that the record id is the way back, and the same string was
read as `path:line` shorthand. Making the printed target the handle adds one
grammar line and no node kind: the walk already reaches records by the targets
they hold, so a workspace is one more target, and a relation still joins only
the entities trace draws.
