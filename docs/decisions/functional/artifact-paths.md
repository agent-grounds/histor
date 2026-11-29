# DF-artifact-paths: an artifact row names its path, held or not

**Decision.** A trace artifact row carries the tree path it was recorded at
(`path`, or `path_b64` for a path that is not UTF-8), and the rows sort by
that path. A path a reached capture names without holding it is a row too:
an omission (a secret, a cache, a loss) with its own reason as the `state`,
and a tracked file a disposal's worktree deleted from its `head` with state
`deleted`, both with `object`, `kind` and `bytes` null. Text prints the path
first, then the state, then the kind and object when there are any.
[§FS-trace.5](../../../requirements.md#5-json) [§FS-trace.4](../../../requirements.md#4-text)

Show refuses a `workspace:` selector as it refuses a line: it names no
node, so the refusal is `selector_invalid` and points to trace and restore.
[§FS-show](../../../requirements.md#fs-show-one-record-object-or-entity)

**Why.** Trace of a disposal answered with one `artifact file object:<12>`
line per file: a person could count the files but not name one, and could
not see what the disposal deliberately left out or what the worktree had
deleted, though the record says all three. The tree path is what the record
already holds and what restore lays the observation out by, so naming it
adds one field and no new collection. An omitted or deleted path is not a
gap: nothing required is missing, so it does not turn the answer partial;
it is a fact about the capture, and the artifacts are where trace lists the
capture's paths. Using the reason as the state keeps one row shape and reads
as what the answer holds for that path. Show answers one record, object or
entity; a workspace resolves to records, so pointing to trace, which answers
from them, is the smallest honest reply.

**Alternatives.** A separate `omitted` collection mirroring the restore
manifest was rejected: it adds a key to every trace answer to carry rows
that are per-path facts the artifact rows already order by path. Showing a
workspace's capture records was rejected: show prints one thing, and a
workspace may have many captures.
