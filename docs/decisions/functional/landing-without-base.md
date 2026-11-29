# DF-landing-without-base: a landing the checkout cannot tell is a gap

**Decision (R2-28).** When the checkout lacks the pull request's base oid, as
a `--from-json` file from a gh whose `pr view` cannot print `baseRefOid` gives
it, the pull request's commits are the head's commits the merge commit does
not contain, `git rev-list HEAD ^MERGE`, and the rebase and squash rules of
[§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 1 apply to them unchanged. When that set is empty, because
the merge commit already contains the head, the style is `null`. The node
carries `merge_style`, and a merged pull request whose `merge_style` is not a
string carries the gap `no_landing_observed`: its merge commit lands, and the
landing of its other commits is undetermined. `keep --help` names the fields
the landing reads. [§FS-sources.6](../../../requirements.md#6-forge) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** A forge rebase and a squash both write new commits, so the head's
commits outside the merge commit are the same set the base oid selects, and
the same pull request kept online or from gh's JSON lands the same commits.
A head the merge commit already contains, a fast-forward, leaves nothing in
the checkout that says where the pull request began; any range back from the
merge commit would be a guess. The answer instead says that the landing is
undetermined, so a line from an earlier commit that reaches no pull request
is never read as a complete answer. The gap reuses `no_landing_observed`
rather than adding a code: no landing is observed for those commits.

**Alternatives.** Taking the merge commit's first parent as the base was
rejected: in a fast-forward it pairs the merge commit with itself and records
a complete-looking `rebase` that drops the earlier commits. Listing the
first-parent commits as candidates was rejected for the reason
[§DF-merge-styles](merge-styles.md#df-merge-styles-every-commit-a-merged-pull-request-landed-lands-it) gives, and because nothing bounds the range. A new gap code
was rejected as a larger vocabulary for the same fact.
