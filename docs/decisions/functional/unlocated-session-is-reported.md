# DF-unlocated-session-is-reported: keep --all reports a session it cannot locate

**Decision (D41).** When `keep --all` meets an accounting-named session whose
transcript it cannot locate, the record carries the session as an `unheld`
item, `part-of` its root, with an `accounting-transcripts` gap; the result
carries a `bytes_missing` finding naming it, the receipt is `null`, and the
call exits 0. A repeat that matches the record reports the same finding. A
single-target keep of the same session still refuses, exit 1, and a named
transcript that cannot be read still refuses the reconciliation, unless the
scope already holds that session
([§DF-held-session-source-may-vanish](held-session-source-may-vanish.md#df-held-session-source-may-vanish-a-held-sessions-vanished-transcript-blocks-nothing)). [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** Before, the session showed up only as a coverage row in the body:
the call answered `held` with a receipt and no findings, so a caller that
checks the receipt believed every session was held. Refusing the whole
reconciliation instead would leave every root of the scope unheld for one
session that cannot be found, which is the larger loss. An unheld item keeps
the call honest the way a warn-policy revision observation does
([§FS-keep.5](../../../requirements.md#5-strictness)): the record says what was missed, the receipt is withheld, and the
same question gives the same bytes on a repeat.
