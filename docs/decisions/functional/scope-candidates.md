# DF-scope-candidates: a cross-scope ambiguity lists the scopes

**Decision.** When an unqualified selector matches in more than one
authorized scope, the refusal (`selector_ambiguous`, exit 2) lists the
matching scopes' names as its candidates, sorted, exactly as `keep` lists
them for a target several scopes declare (`identity_conflict`).
[§FS-identifiers.7](../../../requirements.md#7-ambiguity-and-absence)

**Why.** The selector is already exact in each scope; what the caller lacks
is the scope, and the one way to supply it is `--scope`. Listing the names
it takes is the smallest answer that makes the refusal actionable, and it is
the answer `keep` already gives, so the two verbs agree. Only authorized
scopes are probed, so nothing outside the caller's view is disclosed.

**Alternatives.** An empty list was the earlier behaviour: correct but it
sends the caller looking for which scopes to name. Repeating the selector
once per scope was rejected: the entries would be identical strings and
still not say which scope each one means.
