# DF-every-invocation-has-its-start-record: rhei-prompts is graded per agent invocation

**Decision.** A root's `rhei-prompts` row is `present` only when every
prompt and config its start records name as stored originals is held with
those bytes and every agent invocation the root's accounting records has a
start record. An invocation record names its invocation by `invocation_id`;
it has a start record when some held agent start record (`kind` `agent`),
the root's own under
`runtime/evidence/runs/` or a Panta member's under
`.panta/runtime/evidence/runs/`, names the same `invocation_id`. When any has
none, the row is a `gap` with reason `N of M agent invocations without a
start record`, where M counts the invocation records naming an
`invocation_id` and N those no start record names; with missing bytes too,
the reasons are `K recorded bytes missing; N of M agent invocations without
a start record`. A root whose start records name no stored object stays
`missing_evidence`
([§DF-absent-evidence-is-a-gap](absent-evidence-is-a-gap.md#df-absent-evidence-is-a-gap-a-root-that-recorded-nothing-is-a-gap-not-not_applicable)).
[§FS-sources.5](../../../requirements.md#5-prompts) item 3
[§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps)

**Why.** Grading only the objects the start records name read the start
records as the whole of what ran. They are not: rhei writes an invocation
record for every agent invocation, but a start record only when it records
evidence, so a plan laid before rhei recorded evidence and run again after
holds start records for its later runs alone. Before a Panta member held its
project's records every such member read `missing_evidence`; once it held
them, a member with start records for 3 of its 18 agent invocations read
`present`, though the prompts of the invocations that wrote and reviewed its
code were held nowhere. The accounting record is the one list of the agent
invocations a root ran, so it is the list the prompts are graded against,
as the spawn records are the list the accounting is graded against
([§DF-uncovered-agent-task-is-a-gap](uncovered-agent-task-is-a-gap.md#df-uncovered-agent-task-is-a-gap-an-agent-task-no-invocation-record-covers-is-a-named-accounting-gap)). Matching by `invocation_id`, the key
rhei writes into both records, reads only held bytes and needs no harness
format. A program's start record records no agent's prompt, so it starts no
agent invocation. A record naming no `invocation_id` is not counted here.
It was once taken for a record of a rhei older than evidence, but rhei has
written `invocation_id` on every invocation record since its first, so such
a record was rewritten, and the `accounting` row judges it
([§DF-record-names-its-own-start-record](record-names-its-own-start-record.md#df-record-names-its-own-start-record-an-invocation-record-is-judged-by-its-own-start-record-and-one-that-names-none-or-anothers-is-a-gap)).

**Alternatives.** Matching by the start record's file name, the first 32 hex
digits of the SHA-256 of the invocation id, was rejected: the file name is
rhei's storage key, while the `invocation_id` inside the record is the fact.
Restricting the check to session-bearing harnesses was rejected: rhei
records the prompt of every agent it spawns, whatever its family, and a
program writes no invocation record to check.
