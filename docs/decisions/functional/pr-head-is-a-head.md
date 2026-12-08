# DF-pr-head-is-a-head: a pull request's head is a head of every work it is part of

**Decision (H2, extends DF-heads-need-review).** Where `reviewed-code` is
required, the `head_oid` of a pull request the answer reaches, as its newest
observation names it, is graded as a head of every work the pull request is
`part-of`, unless a `superseded-code` row names it in a record later in
chain order than the newest observation that names it as its pull request's
head. It needs no `produced-code` row: a head no capture holds is graded all the same. With no
`reviewed-code` row for it, it gets a coverage row in state `gap` and the gap
`review_absent`, each with that revision as subject, so the answer is
`partial`. It is also one of the heads a revision that `lands` such a work is
graded through
([§DF-work-landing-is-graded-through-its-heads](work-landing-is-graded-through-its-heads.md#df-work-landing-is-graded-through-its-heads-a-copy-that-lands-a-work-is-graded-on-the-reviews-of-that-works-heads)).
[§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 6
[§FS-revisions.1](../../../requirements.md#1-roles) item 2

**Why.** A head was only a revision some keep held as `produced`. A commit
made with `--no-verify`, by a program, by a cherry-pick or by the forge's
"Update branch" carries no `Histor-Work:` trailer, so neither the hook nor the
reconcile binds it, and nothing held it. Under a squash merge the landed copy
carries no trailer either, so no subject of the answer was that head or a
copy of it: a merged pull request whose shipped head nobody reviewed answered
`complete`, and a gate on `trace --require-complete` passed it. The pull
request is the forge's statement of what was shipped, and its node already
names that head ([§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 3); the `part-of` relation its
block asserts already names the works it ships. Grading that head reads two
facts the walk retains, adds no state, option or gap code, and gives the same
bytes from the same chain prefix. A head a keep declared superseded after
the forge last named it is an old observation of a branch since rewritten,
not what was shipped, so it is left out, as a superseded produced revision is.
A supersession the forge contradicts afterwards is not: a caller declares
the successor before it force-pushes, and when that push never lands, or a
cherry-pick carries another plan's trailer and that plan's keep supersedes
it, the forge's newer observation still names the old head as the one it
ships, and the forge's word is the newer fact. Ordering the two by the chain
costs at most a false `partial` until the forge is observed again, which a
gate does before it reads the answer; ignoring the order gave a false
`complete` for a merged pull request whose shipped head nobody reviewed.

**Alternatives.** Holding the pull request's head as `produced` inside `keep
pr:` was rejected: a pull request's observation would then bind code to a
work by the forge's word alone, and a forge observation would hold revision
bytes that may not even be fetched yet. Leaving the head to the caller,
who should keep it, was rejected as the only guard: a caller that forgets
leaves a false `complete`, which is the one answer a gate must never get
wrong.
