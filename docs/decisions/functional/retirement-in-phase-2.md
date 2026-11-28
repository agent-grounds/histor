# DF-retirement-in-phase-2: retirement archive intake waits for phase 2

**Decision (R4).** Phase 1 does not follow ephor's retirements. A retired plan
whose later edits histor never held is reported as the gap
`retired_plan_unindexed_phase1`, with ephor's ledger entry as evidence, and an
owner can still capture the archived root with an ordinary `keep`. Any future
automatic deletion of the archive must call `histor keep --dispose` first.
[§FS-workspace.5](../../../requirements.md#5-retirement) [§FS-trace.6](../../../requirements.md#6-gap-codes)

**Why.** Histor gates deletions, not moves. Retiring a plan moves it into
ephor's archive and deletes nothing, and in phase 1 no histor caller or fleet
script deletes that archive automatically, so the unheld bytes still exist and
the answer can say so honestly. Histor works with rhei alone, and ephor is an
addition: a phase-1 ephor adapter would make the smallest useful release
depend on that addition, to cover bytes that phase 1 never destroys.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)
