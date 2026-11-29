# DF-unreadable-invocation-is-reported: an invocation record histor cannot read is reported, never skipped

**Decision (D41, extended).** An invocation record of a rhei root that is not
a JSON object, as one a crash truncated, establishes no run, task, session or
model row. Its bytes are held like any other file of the root. The root's
`accounting` row is a `gap` with reason `N of M invocation records
unreadable`, and `keep --all`, with sessions enrolled, carries a
`bytes_missing` finding naming the root and the record, so the receipt is
`null`; the call exits 0 and a repeat reports the same finding. A
`bytes_missing` finding on a result always withholds its receipt.
[§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) item 4
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)
[§FS-sources.5](../../../requirements.md#5-prompts) item 3
[§FS-output.3](../../../requirements.md#3-historresultv1) item 4

**Why.** Before, such a record was skipped silently: the session and task it
named vanished, `keep --all` answered `held` with a receipt and no finding,
and the root's accounting read `present`. That is the silent drop
[§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate) forbids, one step earlier: histor
cannot name the session, so it names the record. Refusing the reconciliation
would leave every root unheld for one damaged file, and repairing or guessing
the record would invent evidence, so the bytes are held exactly and the gap
is reported. The reason is computed from held bytes, so the same chain gives
the same answer, and no new code, state or option is added.
