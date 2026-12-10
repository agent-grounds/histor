# DF-root-found-once: a root several plan-root patterns find is kept once

**Decision.** When more than one plan-root pattern of an origin finds the
same rhei root, as a pattern and a wider one over it, or two patterns that
resolve to one directory, `keep --all` keeps that root once: it is found by
the first of those patterns in declaration order, and that pattern is its
locator. `keep --all --dry-run` counts it under that pattern alone.
[§FS-scope-file.4](../../../requirements.md#4-rules) item 1 [§FS-keep.7](../../../requirements.md#7-reconciling-a-scope)

**Why.** A root is its directory, whatever path leads to it
([§DF-root-identity](root-identity.md#df-root-identity-a-rhei-root-is-its-directory-not-its-path)), so a second pattern that finds it finds no second
root. Before, each pattern added the root again, the record's tree held its
top-level directory twice, and every `keep --all` of the scope refused
`record_invalid` with `duplicate path`: one redundant line in a scope file
stopped the scope's reconcile for good. The first pattern is the one a keep
of the root by path already names as its locator, so both forms record the
same root the same way. Patterns that overlap are a natural thing to write,
a narrow one kept beside a wide one, and nothing is gained by refusing them.
