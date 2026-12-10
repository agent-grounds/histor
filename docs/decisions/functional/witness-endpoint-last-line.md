# DF-witness-endpoint-last-line: publication reads an endpoint as verify reads it

**Decision (bug hunt).** Publication reads the endpoint's last checkpoint as
verify reads a `--witness-file`: its last non-empty line, which must be
exactly one canonical `histor.witness.v1` checkpoint of this scope. An
endpoint with no line at all, missing or empty, admits the first checkpoint.
One whose last line is anything else, a torn append, a reformatted
checkpoint or another scope's, admits nothing: nothing is written and the
publication fails with `witness_failed` until a person repairs the endpoint.
A last checkpoint that lacks only its line feed is whole, and the next
checkpoint still goes on a line of its own.
[§FS-witness.2](../../../requirements.md#2-modes-and-independence) [§FS-witness.3](../../../requirements.md#3-publishing) [§FS-witness.4](../../../requirements.md#4-verifying)

**Why.** An endpoint whose last line did not parse was read as empty, so
after a torn append a forked or rolled-back chain published past another
chain's checkpoint, the decreasing sequence and conflicting head an endpoint
rejects, and glued its line onto the fragment, where verify read neither.
Searching back for an earlier well-formed line would admit by a checkpoint
verify never compares while verify still reads the endpoint as `malformed`;
its last line is the one state both sides read the same way. Refusing costs
a person the repair of a file that already needs one, as a conflict does.
