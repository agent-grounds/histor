# DF-dispose-refuses-mixed-ownership: a disposal refuses what another scope enrolls

**Decision.** A disposal boundary holding a rhei root that another authorized
scope enrolls and the disposing scope does not refuses with
`scope_forbidden`, exit 2, before a byte is copied. The refusal
is the same whether `--scope` named the disposing scope or the boundary's one
owner was resolved. Its detail names each such root and the scopes
that enroll it, and its candidates stay empty
([§DF-error-candidates](error-candidates.md#df-error-candidates-candidates-are-for-the-selector-alone)). The way out is the nested repository's: dispose
the root under its owner and remove it, then dispose the boundary. A boundary
that two scopes own as a whole is unchanged: an unqualified disposal refuses
with `identity_conflict` and lists both scopes
([§DF-scope-candidates](scope-candidates.md#df-scope-candidates-a-cross-scope-ambiguity-lists-the-scopes)). [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** The disposal searched for roots only under its own scope's plan
roots, so another scope's root in the boundary was copied into the disposing
scope's vault as ordinary workspace files, with no root item, and the receipt
said held with nothing in `omitted`. That broke one vault per scope
([§FS-privacy.2](../../../requirements.md#2-ownership-and-isolation)): the root's owner held nothing, and the copy sat
where the owner's trace, restore and erase never look. The begin rule
already refuses a scope that would leave a worktree to another owner
([§FS-begin.1](../../../requirements.md#1-the-binding-environment) item 4), and a disposal that would take another owner's root
refuses the same way, with the same code.

**Alternatives.** Leaving the root to its owner with an omission was
rejected: the caller's check accepts every omitted path and then deletes it,
so the receipt would answer held for a root its owner may never have held,
and checking the owner's vault would be a cross-scope lookup. Listing both
scopes as candidates was rejected: neither `--scope` holds the whole
boundary, and a caller reads candidates as the values to retry with.
