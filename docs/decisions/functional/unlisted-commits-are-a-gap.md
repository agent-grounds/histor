# DF-unlisted-commits-are-a-gap: a pull request whose commits the keep could not list is a gap, and its last listing stands

**Decision.** Keeping a pull request lists its commits in the enrolled
checkout from its head and base oids, or its merge commit without the base.
When it cannot, because no checkout is enrolled under the alias, the forge
names no head oid, the checkout lacks the head, or it has neither the base
oid nor the merge commit, the observation relates the head alone and records
`commits_undetermined`, a detail naming what was lacking and the step that
lists them; keep reports the same as a finding beside its receipt. Trace
reads that observation as not knowing the pull request's commits rather than
as knowing it has only its head: the commits of the newest observation that
listed them keep counting beside its own, and the pull request has the gap
`commits_undetermined` until a newer keep lists them. The detail is part of
the observation's identity, so a keep after the checkout gained what it
lacked appends rather than repeating the unlisted one. No fallback guesses the
base from a local branch.
[§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 6 [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 7 [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads) item 7

**Why.** The newest observation decides a pull request's commits
([§DF-pr-works-follow-the-newest-observation](pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one)), and an observation that could
not list them related the head alone. So one weaker keep, a `keep --all` sync
that never fetches or a wiring whose `git fetch` of the base failed and went
on, silently dropped every commit an earlier keep had listed, took the works
behind them out of the answer, and turned a partial answer complete, the
break that relating the commits closed ([§DF-pr-commits-are-part-of-it](pr-commits-are-part-of-it.md#df-pr-commits-are-part-of-it-a-pull-requests-commits-are-part-of-it-so-its-answer-names-every-work-behind-them)). Not
knowing is not the same fact as knowing less: the answer keeps what was last
known, says what it does not know, and names the step that would let it know,
as an undetermined landing does ([§DF-landing-names-the-lack](landing-names-the-lack.md#df-landing-names-the-lack-keep-names-what-an-undetermined-landing-lacks)).

**Alternatives.** Falling back to the merge base with the local
`origin/<base>` was rejected: a local base branch behind the forge's base
lists the base's own newer commits as the pull request's, which puts other
pull requests' works into this one, a misattribution the answer would call
complete. Refusing the keep was rejected: the observation still holds the
head, state, block and landing, which are worth holding. Letting an unlisted
observation keep the older listing without a gap was rejected: the head may
have moved since, so the older listing may name a commit the pull request no
longer carries, or miss one it now does.
