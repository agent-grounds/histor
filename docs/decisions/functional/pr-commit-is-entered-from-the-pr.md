# DF-pr-commit-is-entered-from-the-pr: a pull request reaches its commits, and a commit never reaches the pull requests that carry it

**Decision.** The trace walk follows the `part-of` relation an observation of a
pull request records from one of its commits to it, basis `observed` and
locator `pull.json`, only from the pull request's side, as it follows
`rewrites` only from the work's side. A query of the pull request reaches each
of its commits and every work they are `part-of`. A query that reaches a
commit before the pull request, whether it names the commit, another pull
request that carries it, or anything else that reaches it first, never enters
a pull request through that relation, so it never joins that pull request's
works. A pull request a query reaches some other way, as one a keep declared
`part-of` a work of the query, still reaches its commits. A join the pull
request's block makes is entered the same way
([§DF-a-block-join-is-entered-from-the-pr](a-block-join-is-entered-from-the-pr.md#df-a-block-join-is-entered-from-the-pr-a-work-never-reaches-a-pull-request-through-that-pull-requests-block)).
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 1 [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 6

**Why.** The relation says that the pull request carries the commit
([§DF-pr-commits-are-part-of-it](pr-commits-are-part-of-it.md#df-pr-commits-are-part-of-it-a-pull-requests-commits-are-part-of-it-so-its-answer-names-every-work-behind-them)), so that the answer about the pull request
names every work behind its commits. Followed from the commit, it said the
reverse: that the commit's answer is every pull request that carries it, and
through each of them every work of those pull requests. Stacked pull requests
share their lower commits, as does a follow-up retargeted after a squash, so
the lower pull request's answer took in the upper one's works, sessions,
models and cost and said `complete`, and in enforce mode its gate was held by
another plan's state. A query of one commit answered with the works of every
commit of its pull request. Entering only from the pull request keeps what the
relation was added for and adds nothing to any other query, which then reads as
it did before the relation existed.

**Alternatives.** Recording only the head commit was rejected: it leaves a
commit another work made out of the pull request's answer, the break the
relation closes. Recording the range only for the newest pull request that
carries a commit was rejected: which pull request carries a commit is the
forge's fact about each one, and stacked pull requests each carry it. Making
the commit's own works the only ones a pull request reached through it may
add was rejected: the walk already enters no work from another, and the
direction alone is what joined the two pull requests.
