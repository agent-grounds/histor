# DF-a-work-is-recorded-by-a-policy: a work is recorded only by a record that retains a policy

**Decision.** The scope has recorded a work when a `bind`, `capture` or `loss`
names it in its `work` array: the records that retain a policy, as `begin`
and a keep under the work write them. A work only a relation names, as a
commit's trailer or a pull request's block does, or only a `declare`'s or an
erasure's `work` array, is not recorded. `link` refuses such a work as an
endpoint, `begin --work` refuses it, a block line naming it joins nothing,
and trace grades it as `work_unrecorded`. `keep --work` records it, since its
own `capture` or `loss` retains a policy and names the work
([§DF-keep-work-is-recorded](keep-work-is-recorded.md#df-keep-work-is-recorded-keep---work-records-the-work-it-names-on-first-use-as-before)). Trace grades every
work of an answer: one whose newest binding record's policy cannot be read
is a `missing_required` gap of its own, never skipped.
[§FS-link](../../../requirements.md#fs-link-declare-a-missing-association) item 2 [§FS-keep.3](../../../requirements.md#3-roles-and-options) item 5 [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 6 [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 7

**Why.** The rule was any record's `work` array, and for `link` any relation
endpoint. A work only a copied trailer named was a relation endpoint, so
`link --as part-of` took it, and its `declare` record named it in its `work`
array, so from then on it counted as recorded: trace stopped reporting
`work_unrecorded` and skipped grading it, the pull request said `complete`
with a work no `begin` ever bound in its block, and `begin --work`
accepted it. A person reading the gap's own advice that
nothing bound the work could follow it into a false complete with one link.
A record that retains a policy is what says what a work requires, so it is
the only record that can make the work known; a declaration asserts a
relation about entities, and an erasure copies the works of what it erased.
Skipping a work whose policy could not be read relied on another gap being
raised about the same bytes, which a policy object that hashes right but is
no policy never raised.

**Alternatives.** Keeping the namespace rule for `link` and fixing only
trace was rejected: the `declare` would still make `begin --work` accept
the work and a block line join it. Refusing a link whose other endpoint is
recorded but leaving the trailer-only work linkable as a source was rejected:
either endpoint lands in the `work` array. Grading a work whose policy
cannot be read under a sibling's policy was rejected, for the reason
[§DF-each-work-is-graded-on-its-own](each-work-is-graded-on-its-own.md#df-each-work-is-graded-on-its-own-each-work-of-an-answer-is-graded-on-its-own-rows) gives.
