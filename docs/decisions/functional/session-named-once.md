# DF-session-named-once: a session several records name is held from the one that locates it

**Decision.** When more than one invocation record names the same session
(same origin, harness and native id), in one root or across roots, the scope
holds it once. Its naming record is the first that carries an absolute
`cli_session.store_path`, else the first that names it, with roots in
`keep --all` order and records in byte order. The session is `part-of` that
record's root and run; `keep --all --dry-run` counts it once, under that root's
plan-root pattern; a single-target keep of the session resolves to the same
record. [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** Before, the first record to name the session won, whatever it said.
A record naming the session by id only, met before one naming its transcript
path, left the session unheld (or a single-target keep refusing with
`bytes_missing`), and swapping which root carried the path changed the
answer: the same held sources gave different bytes depending on directory
order. The dry run summed per-root counts, so it reported more sessions than
`keep --all` holds. A record that names the path is strictly more
information than one that does not, so preferring it makes the result depend
on what the accounting says, not on where it was found. Keeping one naming
record keeps the record the size it already was; the other roots that name
the session relate it from their own records
([§DF-session-part-of-every-naming-root](session-part-of-every-naming-root.md#df-session-part-of-every-naming-root-every-root-that-names-a-session-relates-it)).
