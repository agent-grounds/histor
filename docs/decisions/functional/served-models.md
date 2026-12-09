# DF-served-models: a model row names the model that served it

**Decision.** Holding a `claude-code` session, a keep reads one field from
its transcript and from each subagent transcript under `subagents/`: the
`message.model` of each `assistant` line, `<synthetic>` and empty values
aside. The session's item row records the distinct models of each file as
`served`. Trace joins them to the invocation model rows through each row's
`transcripts`, from the newest reached capture of each session:

- A row whose requested model served its sessions' own transcripts, or whose
  sessions name no model, is unchanged.
- Otherwise the row names the first model that served them, in byte order,
  and keeps the requested one as `requested`. Its counts and spend stay, since
  they are the same invocations.
- Each other model that served a transcript of those sessions, a subagent's
  included, and that no invocation row of the same subject, role and harness
  names, adds such a row for the row's requested model: `source_unit`
  `transcript`, counting the transcripts it served, with `requested` the
  row's requested model and no spend of its own, `known_micro_usd` `null` and
  `unknown_count` `0`. Two rows that requested different models, each with a
  subagent on a third, give the third two rows, one per request, rather than
  crediting one request with both rows' transcripts.

The PR block prints `Histor-Model: <role> <model> <harness> <invocations>`, then
the source unit when it is not `invocation`, then `requested <requested>` when
the row carries one:

```text
Histor-Model: implement model-a claude-code 3
Histor-Model: implement model-b claude-code 3 requested model-a
Histor-Model: implement model-c claude-code 2 transcript requested model-a
```

[§FS-sources.8](../../../requirements.md#8-served-models)
[§FS-trace.7](../../../requirements.md#7-the-pr-block) item 2
[§FS-coverage.6](../../../requirements.md#6-models-and-cost)

**Why.** A pull request should be attributable to the models that made it,
and rhei's accounting records the model it asked for. Under a fallback model,
or in a subagent the agent started on a model of its choosing, another model
wrote the code, and the rows and the block named only the requested one. The
held transcript already says which model answered each reply, so the fact is
in custody and needs no new source.

**Why it is not decoding.** Decoding is praktor's
([§FS-sources.4](../../../requirements.md#4-decoding-is-not-histors)). The served model is one field per line: histor reads no text,
tool call, order or turn boundary, so it neither depends on the transcript's
turn structure nor keeps anything of it but a model id, which the accounting
already records in the same form.

**Why the rows take this shape.** Keeping the invocation row and changing its
`model` only when the requested model served none of its sessions keeps the
common case, where the requested model answered, byte for byte as it was in
JSON, text and the block. A full fallback then reads as the model that wrote
the code, with the request kept beside it
([§FS-coverage.6](../../../requirements.md#6-models-and-cost) item 1). Splitting an invocation's count or spend between
models would need per-reply accounting, which neither rhei nor the transcript
gives, so a further model's row counts transcripts instead, a unit of its own
(item 3), and carries no spend, which its invocation row already counts
(item 4). The first served model in byte order is arbitrary but stable, as
the projection must be
([§FS-trace.8](../../../requirements.md#8-projection-stability)). A model
that already has a row under the same role and subject needs no second one,
so a subagent on its session's model adds nothing.

**A subagent not held.** A subagent whose transcript the session does not
hold, a meta file standing alone or a link where its transcripts would be,
names no model, so the rows would read as complete without it. Its session's
`accounting-transcripts` row is a gap naming it instead
([§DF-subagent-is-part-of-its-session](subagent-is-part-of-its-session.md#df-subagent-is-part-of-its-session-a-subagents-transcript-is-held-as-part-of-its-session)),
so no answer that reaches the session reads as complete.

**Freshness.** The models are read from the bytes a keep stages, as it
stages them, in the one read that hashes them
([§DF-capture-identity](capture-identity.md#df-capture-identity-a-capture-is-recognized-by-a-time-free-identity)).
An earlier read, at the walk, left a window: a reply appended between it and
the staging was held with its model unread, and every later keep of the
same bytes was a repeat that discarded its own read with what it staged. Read as staged, the models name exactly the replies held. The `served`
rows are also part of the session's inventory, so a session held before
histor read served models, whose capture records none, is captured anew by
the next keep rather than repeated with its models unread forever.

**Lenient lines.** The harness serializes a reply with JavaScript's
`JSON.stringify`, which writes a lone UTF-16 surrogate in a string as an
escape a strict JSON reader refuses. That one escape anywhere in a reply's
line would drop the reply's model unread, so a line a strict read refuses is
read again with every surrogate escape read as U+FFFD; nothing but the model
is kept either way.
