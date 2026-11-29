# DF-landing-names-the-lack: keep names what an undetermined landing lacks

**Decision (E2E r3).** When keeping a merged pull request leaves its
`merge_style` `null`, keep's result carries a `no_landing_observed` finding
for it, beside the receipt, naming what was missing: an enrolled checkout of
its repository, the merge commit in that checkout, the head oid in that
checkout, with `git fetch <remote> refs/pull/<N>/head` to fetch it, or a base
oid when the merge commit already contains the head. The finding withholds
nothing: the pull request's bytes are held, and the record is the one the
keep would append without it. [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 1

**Why.** An ordinary clone of a forge repository fetches the base branch and
never the pull requests' heads, and after a forge rebase merge the head's
commits are reachable from no branch. Keeping such a pull request is the
common case, and it lands only the merge commit. Trace reports the gap from
the records, but the records cannot say why the checkout fell short; only the
keep that read the checkout knows. Naming the missing oid and the ref that
carries it at that moment makes the complete landing one fetch and one repeat
keep away, and a line from an earlier commit then reaches the pull request.
The finding reuses the gap's code, since it reports the same fact the gap
will.

**Alternatives.** Fetching the head from the forge was rejected: histor
follows git and never writes the user's repository or reaches the network
for a landing. Naming the cause in trace's gap detail was rejected: trace
reads records, so the detail could only guess at a checkout it never saw,
and the same question would answer differently as the checkout changed.
Recording the cause in the observation was rejected: it would make a
checkout's state part of the pull request's identity. Withholding the
receipt was rejected: the pull request is held, and only a target the call
could not hold withholds it.
