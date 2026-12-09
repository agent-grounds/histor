# DF-pr-joins: a kept pull request's block joins it to its works

**Decision (E2E-3).** Keeping a pull request reads the `Histor-Work:` lines
between the `histor:v1` markers of its description and records the pull
request `part-of` each well-formed work, with basis `observed` and locator
`pull.json`, whatever the pull request's state. A malformed value, or a work id
that appears elsewhere in the description, joins nothing. The merge commit the
observation `lands` reaches those works through the pull request, so a squash
commit traces to its work and `--format pr` lists it. The join is followed
from the pull request only, so a query of the work reaches the pull requests
a keep declared its own, not every one whose block names it
([§DF-a-block-join-is-entered-from-the-pr](a-block-join-is-entered-from-the-pr.md#df-a-block-join-is-entered-from-the-pr-a-work-never-reaches-a-pull-request-through-that-pull-requests-block)). A join stands only
while the newest observation's block names it and something besides the
block ties its work to the pull request ([§DF-pr-works-follow-the-newest-observation](pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one)). [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests)

**Why.** The block is the carrier histor writes for a pull request, as the
trailer is for a commit; a block that is spliced and never read leaves a
squash commit at `no_record`. Reading it in the keep puts the join in the same
append as the held `pull.json`, so the same question gives the same bytes and
no answer reads the forge again. `observed` says the forge reported it, unlike
a caller's `declared` `--work`; both may coexist. Only the block is read, so a
work id quoted in prose never joins.

**Alternatives.** Linking the merge commit directly to each work was rejected:
the commit `lands` the pull request already, and an open pull request has no
merge commit but still names its works. Copying the works into the record's
`work` array was rejected: that array is what the caller binds, and a forge
fact is a relation like the trailer's. [§DF-trailer-joins](trailer-joins.md#df-trailer-joins-a-held-commits-trailer-joins-it-to-its-work)
