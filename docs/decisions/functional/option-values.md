# DF-option-values: an option value is checked against the form the option takes

**Decision.** `--at` and `--rev` each take one selector form, and a value of
any other form is refused with that form in `detail`: `--at takes
record:<12-64 lowercase hex>, not "HEAD~1"`. A value spelled as the form
(`record:`, `git:`, or bare hex for `--rev`) keeps its own reason after it, so
`--rev git:feat` says the git id must be lowercase hex. `--rev` resolves no
ref name. Each `--code-base REPO` must be a readable git repository; a path
that is none is a `usage` error, exit 2, before anything is read or written.
[§FS-identifiers.2](../../../requirements.md#2-parsing)
[§FS-identifiers.5](../../../requirements.md#5-repository-context)

**Why.** An option value was parsed as a positional selector and got its
hints: `--at HEAD~1` and `--rev feat` answered "lines are line:feat:<start>",
a form neither option takes, and `--rev git:feat` said only that hex was
wanted. Naming the option's form keeps a retry one edit away, as
[§DF-selector-hints](selector-hints.md#df-selector-hints-a-malformed-selector-names-the-form-it-came-closest-to)
does for the selector. A `--code-base` that does not exist was read as one
holding nothing, so a mistyped path exited 0 without a word; it is checked
once, up front, where the caller can still fix it.

**Alternatives.** Resolving a ref name for `--rev` in a readable `--repo`,
as `keep --repo` does, was rejected: keep resolves once and records the oid,
while a read that resolved a ref would answer other bytes for the same
question once the ref moves, and `git rev-parse` already names the oid.
Reporting a missing `--code-base` as a gap or finding was rejected: it is
the caller's typo, not a fact about the store, and a refusal costs nothing
to retry.
