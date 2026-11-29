# DF-empty-id-names-none: an empty id in a rhei record names nothing

**Decision.** An empty string in a field a rhei record names an entity by
(`run_id` and `task_id` of an invocation record, `id` of `runtime/run.json`,
`cli_session.id`, `agent_family`, `agent`, and `task` of a spawn record) names
nothing, exactly as an absent field does. No run, task or session comes from
it, and an empty `agent_family` falls back to `agent` as a missing one does.
The record is otherwise read as usual: its bytes are held and it still counts
toward the root's model rows.
[§FS-identifiers.1](../../../requirements.md#1-grammar) [§FS-identifiers.2](../../../requirements.md#2-parsing) [§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish) [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** An empty `run_id` became the node `rhei:<origin>/<root>/run/` and an
empty `cli_session.id` the session `session:<origin>/<harness>/`, which keep
listed and trace printed, yet histor's own parser refuses both selectors for
their empty component. An answer must only print what can be asked again.
Treating empty as absent reuses the behaviour every record without the field
already has, so nothing new appears in the surface; reporting such a record as
malformed would add a finding for a value that carries no information.
