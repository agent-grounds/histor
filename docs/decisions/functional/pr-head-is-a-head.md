# DF-pr-head-is-a-head: a pull request's head is a head of every work it is part of

**Decision (H2, extends DF-heads-need-review).** Where `reviewed-code` is
required, the `head_oid` of a pull request the answer reaches, as its newest
observation names it, is graded as a head of every work the pull request is
`part-of`. It needs no `produced-code` row: a head no capture holds is
graded all the same. No `superseded-code` row leaves it out, whenever it was
recorded; only a pull request whose newest observation's `state` is
`closed`, closed without merging, has no head graded. With no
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
bytes from the same chain prefix. A pull request closed without merging
shipped nothing, and it is already read as abandoned work
([§DF-abandoned-work](abandoned-work.md#df-abandoned-work-a-closed-pull-request-reads-as-no-landing-observed)),
so its head is no head; one reopened is observed `open` again and graded.

**Amended: no supersession retires it.** The first form left out a head a
`superseded-code` row named, and then one named by a supersession recorded
later in chain order than the newest observation naming the head. Neither
holds. A supersession is a keep's statement about the local branch; the
forge's head is the forge's, and nothing in a supersession says the forge
stopped shipping it. A merged pull request's newest observation is final,
yet a keep that superseded its head afterwards, as a settle step does for a
produced head that is not an ancestor of the local `HEAD`, retired the head
it shipped and turned the answer `complete` with nobody's review of it. The
chain order was no guard either: a repeat `keep pr:` that gets the same
answer is a `noop` and appends nothing
([§FS-append.3](../../../requirements.md#3-idempotency)), and `keep --all`
never asks again about a merged pull request, so the observation's place in
the chain does not move when the forge is asked again, and a supersession
recorded after it, of this work's head or of a cherry-pick of it under
another work, retired the head for good. Grading the newest observation's
head always costs at most a false `partial` after a rewrite and before the
forge reports the new head: the push changes the forge's answer, so the next
`keep pr:`, which a gate runs before it reads the answer, appends a new
observation naming the new head. A push that never landed, or a branch the
forge moved itself, keeps the old or the forge's head graded, which is the
truth.

**Alternatives.** Retiring a head by a supersession recorded after the
observation, keyed by work, or with the index of the last time the forge
was asked stored even for a repeat answer, was rejected: each still lets a
keep about the local branch overrule the forge about a merged pull
request, and each adds state that only narrows the window. Holding the
pull request's head as `produced` inside `keep pr:` was rejected: a pull request's observation would then bind code to a
work by the forge's word alone, and a forge observation would hold revision
bytes that may not even be fetched yet. Leaving the head to the caller,
who should keep it, was rejected as the only guard: a caller that forgets
leaves a false `complete`, which is the one answer a gate must never get
wrong.
