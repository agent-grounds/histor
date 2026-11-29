# DF-scope-unknown: an unknown name is a usage error, a missing vault is not

**Decision.** A scope name that has neither a scope file nor a vault is
`scope_unknown`, exit 2, and that check comes before authorization, so an
unknown `--scope` is never reported as `scope_forbidden`. A scope that is
known, by its scope file, but whose vault is missing or moved is
`scope_unknown`, exit 1, as is a call made with no authorized scope at all.
[§FS-cli.3](../../../requirements.md#3-which-scopes-a-call-may-see)
[§FS-cli.4](../../../requirements.md#4-exit-codes)

**Why.** Exit 2 tells the caller to change its arguments; exit 1 tells it the
store is not in the state it should be. A misspelt name is the caller's to
fix, and retrying it fails the same way. A vault that was moved is a fault in
the store's surroundings, the class every other operational error reports
under, and the same command succeeds once the vault is back. Reporting an
unknown name as forbidden would send the caller to `HISTOR_SCOPES` for a
scope that does not exist; authorization is routing, not confinement
([§FS-privacy.5](../../../requirements.md#5-not-confinement)), so saying that a
name is unknown discloses nothing the scope files do not.

**Alternatives.** Exit 2 for every `scope_unknown` was the earlier behaviour:
one exit per code, but a vanished vault then read as a typo. A separate code
for the missing vault was rejected: the caller's question, "which scope", has
the same answer either way, and the exit already separates the two classes.
