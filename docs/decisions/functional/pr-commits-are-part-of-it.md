# DF-pr-commits-are-part-of-it: a pull request's commits are part of it, so its answer names every work behind them

**Decision.** Keeping a pull request records each of its commits `part-of` the
pull request, with basis `observed` and locator `pull.json`: the head the
forge names and, in the enrolled checkout that has that head, every commit
between the base and the head, `git rev-list HEAD ^BASE`, or `^MERGE` for a
merged pull request whose base oid the checkout lacks. A query of the pull
request reaches each commit before any work, so every work a keep joined one
of its commits to, by the commit's trailer or by `--work`, is a work of the
answer, graded like the others. A commit `part-of` a pull request is graded
for review through the pull request's head, as a landed copy is.
[§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** A pull request's works were the ones it was `part-of`, by a declared
`--work` or by its block. A commit another work made, by a re-laid plan, a
sibling member in the same checkout or a cherry-pick, sat in the pull request
under its own work, and the walk from the pull request entered the shipping
work first and never crossed into the other ([§DF-works-are-not-crossed](works-are-not-crossed.md#df-works-are-not-crossed-the-walk-never-passes-through-a-work-into-another-work)). The
answer about the pull request left that work out, with its unheld root and
sessions, and said `complete`. The pull request's commit range is a fact the
keep already reads in the checkout to compute the landing, so recording it
there costs one `rev-list`, keeps the join in the append that holds
`pull.json`, and lets trace stay a function of the cut. The head's review
covers every commit below it in the pull request, as it covers a commit its
bundle carries ([§DF-carried-commit-is-graded-through-its-head](carried-commit-is-graded-through-its-head.md#df-carried-commit-is-graded-through-its-head-a-commit-a-held-bundle-carries-is-graded-on-the-review-of-that-bundles-target)), so relating a
commit to the pull request never makes a reviewed answer worse.

**Alternatives.** Reading the commits' trailers in the keep of the pull
request was rejected: an unheld commit's trailer is not read
([§DF-trailer-joins](trailer-joins.md#df-trailer-joins-a-held-commits-trailer-joins-it-to-its-work)), and the commits are held by their own keeps, which join
them. Joining the pull request to each commit's work directly was rejected:
`part-of` the work would claim the pull request for the work, while the
commit is what the work made. Crossing works in the walk was rejected for the
reason [§DF-works-are-not-crossed](works-are-not-crossed.md#df-works-are-not-crossed-the-walk-never-passes-through-a-work-into-another-work) gives.
