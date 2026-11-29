# DF-error-candidates: candidates are for the selector alone

**Decision.** An error's `candidates` lists typed selectors for an ambiguous
or malformed selector, or scope names for an ambiguity between scopes
([§DF-scope-candidates](scope-candidates.md#df-scope-candidates-a-cross-scope-ambiguity-lists-the-scopes)), and nothing else. A `keep --scope S` whose target
another scope owns (`scope_forbidden`), a `begin` whose worktree another
scope owns, and a disposal whose boundary holds what another scope enrolls
([§DF-dispose-refuses-mixed-ownership](dispose-refuses-mixed-ownership.md#df-dispose-refuses-mixed-ownership-a-disposal-refuses-what-another-scope-enrolls)), name those owning scopes in their `detail`; a keep that cannot hold a target names each failed target in its
`detail`. Both carry an empty list.
[§FS-output.5](../../../requirements.md#5-historerrorv1)
[§FS-keep.5](../../../requirements.md#5-strictness)
[§FS-begin.1](../../../requirements.md#1-the-binding-environment)

**Why.** A caller reads `candidates` as "the values to retry with". The
failed target is the selector the caller just passed, and retrying it fails
the same way; the owning scope is not an alternative the caller can choose
under the `--scope` it named. Keeping the field to one meaning keeps the
error contract small, and the detail still says everything that was said.

**Alternatives.** Listing the failed targets and the owning scopes as
candidates was the earlier behaviour: informative, but it gave the field a
second and third meaning. Dropping the names entirely was rejected: a
refusal over several targets would no longer say which ones failed.
