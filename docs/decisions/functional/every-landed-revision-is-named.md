# DF-every-landed-revision-is-named: the PR block names every revision that lands

**Decision.** With `pr_models`, the PR block keeps its review lines as they
were: each review row's `Histor-Reviewed: <reviewed_oid>`, followed by
`Histor-Landed: <landed_oid>` where the row pairs the reviewed revision with a
landed one, which it does when it records its own landed oid or when exactly
one revision lands. After them, every revision that `lands` in the answer and
no line above names adds one `Histor-Landed: <revision>` line, in selector
order. A rebase merge of N commits therefore names its N copies; a squash or
a merge commit, which lands one revision, prints exactly the lines it printed
before whenever a review row pairs it, and gains its one landed line where no
review row is there to pair it.
[§FS-trace.7](../../../requirements.md#7-the-pr-block) item 2

**Why.** A review row took a landed oid only when exactly one revision
landed, and the block printed a landed line only beside a review row's. A
rebase merge of a two-commit pull request lands two copies
([§DF-merge-styles](merge-styles.md#df-merge-styles-every-commit-a-merged-pull-request-landed-lands-it)),
so its block named the reviewed head and nothing landed, though the answer
held both `lands` relations: the block read as unmerged. Pairing a copy with
a review still needs proof that the reviewed revision is the one the copy was
made from, which the answer does not carry, so a copy is named on its own line
rather than guessed into a pair. Printing the further lines after the review
lines, and only for revisions no line named, leaves every block whose landed
revision a review row already pairs byte for byte as it was.

**Order.** The answer holds the `lands` relations sorted
([§FS-trace.5](../../../requirements.md#5-json)), and trace reads no checkout
([§FS-trace.1](../../../requirements.md#1-the-walk)), so the landing's commit
order is not something the answer knows. Selector order is the stable order
it has: the same answer prints the same block
([§FS-trace.8](../../../requirements.md#8-projection-stability)).
