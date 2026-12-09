# DF-unrecorded-session-is-kept-for-its-work: a session no accounting names is kept when a keep names its work, and answers for it as `unrecorded`

**Decision.** `keep session:<origin>/<harness>/<id> --work W` holds a session
that no enrolled root's accounting names, when the scope declares the origin
and gives the harness locators. The session is located by its native id,
chosen among the candidates by their bytes alone, held whole as any session,
`part-of` W and nothing else, and its item says `unrecorded: true`. Trace
grades it by `accounting-transcripts` as any session, and, while no
invocation row of the answer names it, gives it a model row per model its
transcripts served: role `unrecorded`, unit `transcript`, every count of
unknown cost. A session whose transcripts name no model gets one row with
model `null`, which the PR block prints `unknown`. Without `--work` the keep
is refused as before. [§FS-keep.2](../../../requirements.md#2-targets) item 2 [§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1) [§FS-sources.8](../../../requirements.md#8-served-models) item 5

**Why.** Some sessions that change a pull request's code are not run by rhei:
an interactive session a person drove, or an agent another tool launched,
whose commits carry a ledger line naming it. With only accounting-named
sessions kept, such a pull request's answer named the rhei sessions alone
and could trace `complete` with the session that wrote some of its commits
held nowhere: an attribution that is complete by its own grading and false.
The wiring knows those sessions from the ledger and the work they belong to,
so the keep that names both is the authorization phase 1 asks for: the
session is held because a record of the scope says which work it is part
of, not because it was found lying in a store.

**Why `unrecorded`.** No record says which state or task the session ran
in, what model was requested, or what it cost. The transcripts say which
models answered, which is the truth the row can carry; `unrecorded` says
where the rest is missing, and the cost line counts the session as of
unknown cost rather than as free. Once a root's accounting names the session,
its invocation row answers for it, and the `unrecorded` row goes, so nothing
is counted twice.

**Why no start record.** An unrecorded session has no invocation and so no
start record to decide between diverged copies
([§DF-transcript-chosen-by-its-start-record](transcript-chosen-by-its-start-record.md#df-transcript-chosen-by-its-start-record-among-copies-of-a-transcript-the-sessions-own-is-held-or-none)): copies that are one transcript
are held, and diverged ones leave the keep refused as ambiguous.

**Alternatives.** Holding any session a locator finds was rejected: phase 1
takes no arbitrary transcript, and nothing would say which work it belongs
to. Naming the session in the answer without holding it was rejected: the
answer would claim an author whose bytes it cannot show. Giving it a row
with the model the ledger names was rejected: a ledger line is written by
the agent, which the served models are not.
