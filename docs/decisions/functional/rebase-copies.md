# DF-rebase-copies: a rebase merge is read from its copies, whatever its base did

**Decision (attribution E2E, amends DF-merge-styles).** A merged pull
request's rebase landing pairs its N commits, in order, with the N
first-parent commits ending at the merge commit, and each of those must be a
copy of its pair: a non-merge commit that keeps the pair's author line (name,
email and date) and message byte for byte, and makes the pair's change. Two
tests prove the change, either sufficing: the two changes have one stable
patch-id computed without context lines, or the copy changes no path its pair
did not and holds its pair's version of every path the pair changed. A squash
is proven by the same two tests against the pull request's whole change, from
the merge base of the merge commit's parent and the head to the head. A
merge commit whose rebase has a copy that keeps its pair's author and message
but makes another change, a conflicted copy, and one that is neither a rebase
nor a squash, leave `merge_style` `null`: only the merge commit lands, keep
names the copy or says it is neither, and trace reports `no_landing_observed`.
[§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 1

**Why.** The first rule matched the copies by `git patch-id --stable` of
their diffs, and read any mismatch as a squash. A patch-id hashes a diff's
context lines, so it is not the base-independent fingerprint it looked like:
when the base moved past the branch's fork point with an edit within three
lines of the pull request's, every copy's patch-id changed, and when the base
had already made the pull request's change, as the attribution E2E's two
plans did when one landed the lines the other then rebased onto, every copy
came out empty and had none. Either way the rule fell through to `squash`
and landed the merge commit alone, so the earlier copies reached no pull
request and trace answered complete. Dropping the context lines makes a
change applied at a shifted place compare equal; the path test covers the
copy the base left empty or partial, which no diff of its own can match.

The author line and the message are what a rebase keeps and a forge's rebase
merge keeps too, changing only the committer. Requiring them makes a pairing
a statement that each commit was written from its pair, not that two commits
happen to change the same lines: without it a squash merged after a backport
of its first commit read as a rebase whose earlier copy was the backport, and
landed a commit of another pull request. The same requirement is what lets a
copy that changes nothing count: a commit carrying its pair's author, date
and message at its pair's place, holding its pair's result, can only be its
copy.

A conflicted copy is a gap rather than a landing. It is a copy, so the merge
commit is no squash, but its lines are not its pair's: some were written by
whoever resolved the conflict, and landing them would attribute that edit to
the pull request's works, which membership never does for a merger. Saying
the landing is undetermined costs a `partial` answer on a rebase a forge
should never produce; reading it as a squash would cost a false complete.

**Alternatives.** Keeping the patch-id with context and comparing trees was
rejected: a copy's tree is the moved base's, never the head's, which is the
misread this replaces. Replaying each commit onto its copy's parent with `git
merge-tree` and comparing the result was rejected: it writes objects into the
source repository, which histor only reads, and needs a newer git. Matching
copies by author and message alone was rejected: a commit amended or rebuilt
by hand keeps both and may change anything, and the rule would then land a
conflicted copy's resolution. Reading anything not proven a rebase as a squash
was rejected: a squash is the one style whose misreading hides a gap, so it
must be proven like the others.
