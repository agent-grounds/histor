# DF-keep-work-is-recorded: keep --work records the work it names, on first use as before

**Decision.** `keep --work W`, with targets or with `--dispose`, takes any
well-formed W, as phase 1 always has. A W the scope has not recorded is
recorded by the keep itself: its `capture` or `loss` retains the policy and
names W in its `work` array, which is what records a work
([§DF-a-work-is-recorded-by-a-policy](a-work-is-recorded-by-a-policy.md#df-a-work-is-recorded-by-a-policy-a-work-is-recorded-only-by-a-record-that-retains-a-policy)). A malformed id is `selector_invalid`. The one
keep that needs W recorded first is that of a session no accounting names,
whose only tie to a scope is its work
([§DF-unrecorded-session-resolves-to-its-work](unrecorded-session-resolves-to-its-work.md#df-unrecorded-session-resolves-to-its-work-a-session-resolves-to-the-scope-naming-it-and-only-then-to-the-scope-recording-its-work)). [§FS-keep.3](../../../requirements.md#3-roles-and-options) item 5

**Why.** A refusal of a W no record names, `work_unrecorded`, exit 2, was
tried against a work that a trailer copied from another vault mints when
the wiring keeps the commit under it. Phase 1's legacy pack keeps every
item of a pull request made before histor existed under a work no `begin`
ever bound, as an existing vault was kept, so the refusal turned each of
those keeps into an exit 2 and changed every answer the acceptance freezes
for that vault ([§FS-acceptance.5](../../../requirements.md#5-fixture-packs) item 2, [§FS-acceptance.6](../../../requirements.md#6-checks)). The false complete it
guarded against is closed without it. Trace grades each work of an answer
on its own parts, so a work with no root, launch or session of its own is a
gap of its own under a policy that requires them, never covered by a
sibling's rows ([§DF-each-work-is-graded-on-its-own](each-work-is-graded-on-its-own.md#df-each-work-is-graded-on-its-own-each-work-of-an-answer-is-graded-on-its-own-rows)). A block line naming a work
nothing besides the block ties to the pull request joins nothing
([§DF-pr-works-follow-the-newest-observation](pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one)). And a wiring that keeps commits
under their trailers' works honours a trailer only for a work histor shows
it bound, which lives with the wiring, outside this repository.

**Alternatives.** Refusing W with `work_unrecorded` was rejected for the
reason above: it changes the answers of vaults kept before it, which phase 1
freezes. Requiring a `begin` before any keep was rejected for the same
reason, and because a pull request made before histor existed has no launch
to bind. A session no accounting names keeps its refusal: without a recorded
W nothing says which scope it belongs to, since every scope that enrolls
sessions with the usual locators could hold it.
