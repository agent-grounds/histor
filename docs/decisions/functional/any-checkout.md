# DF-any-checkout: a line query blames in any readable checkout

**Decision.** `--repo DIR`, and the current directory a line query falls back
to, may be any readable checkout, enrolled or not. Git reads it for the
revision and the blame alone; it is never matched against the scope's
repositories. Blamed revisions that nothing held matches answer `no_record`,
exit 0, under the scope chosen as for any other query.
[§FS-identifiers.5](../../../requirements.md#5-repository-context) [§FS-trace.10](../../../requirements.md#10-resolving-the-query)

**Why.** The two points disagreed: one asked for an enrolled checkout, the
other blamed any readable one. Refusing an unenrolled checkout would refuse a
fresh clone or a second worktree of an enrolled repository, whose commits have
the same ids and answer the same, and would need the scope file's paths, which
a `--store` read and a scope image do not have; the same question would then
answer from one place and be refused from another
([§FS-trace.8](../../../requirements.md#8-projection-stability) item 2). Blaming wherever git can blame,
as `git blame` does, keeps the surface smallest: a checkout only turns lines
into revision ids, and the held records decide the answer, so an unrelated
checkout honestly matches nothing held.
