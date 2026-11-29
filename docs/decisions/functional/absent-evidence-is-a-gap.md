# DF-absent-evidence-is-a-gap: a root that recorded nothing is a gap, not not_applicable

**Decision (legacy prompts).** A rhei root whose evidence start records name
no stored prompt or config grades `rhei-prompts` as a `gap` with reason
`missing_evidence`; a root that holds no invocation record grades
`accounting` the same way. Neither is ever `not_applicable`, so an answer
that requires them is `partial`, and strict exit 3.
[§FS-sources.5](../../../requirements.md#5-prompts) item 3
[§FS-coverage.1](../../../requirements.md#1-coverage-states)

**Why.** `not_applicable` needs a positive, conditional reason. "No start
records" and "no invocation records" are only absence: a root that ran an
agent before rhei recorded evidence, or whose records were lost, looks the
same as one that ran none, and histor holds nothing that tells them apart.
Grading absence as `not_applicable` let such a root's work answer `complete`
with no prompt held, contrary to the legacy pack, which is specified with
exactly this gap ([§FS-acceptance.5](../../../requirements.md#5-fixture-packs) item 2). The reason is a fixed token, so the
same chain gives the same bytes, and no new state or gap code is added.
