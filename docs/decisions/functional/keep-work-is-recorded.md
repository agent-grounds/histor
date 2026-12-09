# DF-keep-work-is-recorded: keep joins only a work the scope has recorded

**Decision.** `keep --work W`, with targets or with `--dispose`, refuses a
well-formed W the scope has not recorded, one no `bind`, `capture` or `loss`
names in its `work` array ([§DF-a-work-is-recorded-by-a-policy](a-work-is-recorded-by-a-policy.md#df-a-work-is-recorded-by-a-policy-a-work-is-recorded-only-by-a-record-that-retains-a-policy)), with the
code `work_unrecorded`, exit 2, and appends nothing. `begin --work` already
refuses such a work, and a work first enters a scope through a `begin`, so a
keep can only add items to a work the scope knows. A malformed id stays
`selector_invalid`. [§FS-keep.3](../../../requirements.md#3-roles-and-options) [§FS-cli.6](../../../requirements.md#6-error-codes)

**Why.** `--work` writes the work into the record's `work` array, and that
array is what makes a work known: it is where trace finds the policy that
grades the work and where `link`, `begin --work` and `keep --all` look for it.
A keep that accepted any well-formed id therefore created a work out of a
typo, a hallucinated id or a trailer copied from another vault's commit by a
cherry-pick, and the next trace graded it as if a launch had bound it. The
wiring that holds a pull request's commits under their trailers' works needs
to tell that case from every other refusal, because its answer is to hold
the commit under its own work instead; `selector_invalid` also covers a
malformed id or review, so the refusal has a code of its own.

**Alternatives.** Accepting the work and grading it as a gap was rejected:
the keep would still mint the work in the record's `work` array, and every
later answer would carry it. Reusing `selector_invalid` was rejected because
the caller could not route on it. Changing `begin --work` and `link` to the
new code was left for when one of their callers needs to route on it: both
refuse and stop, with nothing to hold instead.
