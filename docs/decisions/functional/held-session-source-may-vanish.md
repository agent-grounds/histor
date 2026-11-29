# DF-held-session-source-may-vanish: a held session's vanished transcript blocks nothing

**Decision (R2-confirm).** When `keep --all` meets an accounting-named session
whose transcript is named but cannot be read, and an earlier record of the
scope holds that session (a `held` item whose objects no erasure withholds),
the call adds no item for it and reports no finding: it keeps every other
root, session, commit and custodian tip, and its receipt stands. A session the
scope has never held still refuses the reconciliation, exit 1, as before.
[§FS-keep.7](../../../requirements.md#7-reconciling-a-scope) item 4

**Why.** Harnesses clean up their session files. Once one is gone, refusing
left the scope stuck: every later reconciliation, timer runs included, exited 1
and appended nothing, so new roots were never captured. That is the larger loss
[§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate)
already names. Its bytes are held and the earlier record still answers for the
session, so nothing is missing from custody. A finding would withhold the
receipt on every later call for a cleanup the harness is allowed to do. Carrying
the earlier item forward would claim an observation this call never made. So
the session is left out, the way an unchanged root adds nothing new.
