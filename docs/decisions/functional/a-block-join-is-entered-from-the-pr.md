# DF-a-block-join-is-entered-from-the-pr: a work never reaches a pull request through that pull request's block

**Decision.** The trace walk follows the `part-of` join a pull request's block
makes, basis `observed` and locator `pull.json`, only from the pull request's
side, as it follows the pull request's commit relation
([§DF-pr-commit-is-entered-from-the-pr](pr-commit-is-entered-from-the-pr.md#df-pr-commit-is-entered-from-the-pr-a-pull-request-reaches-its-commits-and-a-commit-never-reaches-the-pull-requests-that-carry-it)). A query of the pull request reaches
each work its newest block joins. A query that reaches a work first, whether
it names the work, a pull request a keep declared part of it, or one of the
work's commits, never enters another pull request because that pull
request's block names the work. A work's own pull requests are those a
keep's `--work` or a `link` declared part of it, and the pull request head
rule ([§DF-pr-head-is-a-head](pr-head-is-a-head.md#df-pr-head-is-a-head-a-pull-requests-head-is-a-head-of-every-work-it-is-part-of)) still applies in every answer that holds both
the pull request and the join. [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 1 [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 5

**Why.** A pull request's answer names every work behind its commits
([§DF-pr-commits-are-part-of-it](pr-commits-are-part-of-it.md#df-pr-commits-are-part-of-it-a-pull-requests-commits-are-part-of-it-so-its-answer-names-every-work-behind-them)), so the block histor splices into an upper
stacked pull request names the lower one's work through the commit they
share, and keeping that body joined the upper pull request to the lower
work, tied by that same commit. Followed from the work, the join put the
upper pull request into the lower one's answer and into the work's: its head
became a head of the lower work, so the lower pull request turned `partial`
on the upper one's unreviewed commit and its gate waited on another plan, or,
once that commit was reviewed, the lower block named the upper one's
reviewed head and landed copies. The commit relation had been made one-way
for the same coupling, and the block line carries no more than that relation
does: it says the pull request holds the work's code, not that the pull
request is the work's. What says a pull request is the work's is a
declaration, which the wiring makes for every pull request it keeps.

**Alternatives.** Following a block join from the work when the pull
request's head is the work's was rejected: the head is still only a commit
the pull request carries, so a second pull request opened on the same head,
such as a retarget or a backport, would put its other commits, reviews and
landings into the work's answer, and the walk would have to judge each join
against the newest head. Applying the
head rule only to declared joins was rejected: in the pull request's own
answer it would leave a head the forge made and no keep bound ungraded, a
false `complete`. Refusing a block line that only a commit ties was rejected:
the upper pull request does carry the lower work's code, and its own answer
must keep saying so.
