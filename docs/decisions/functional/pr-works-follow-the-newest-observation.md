# DF-pr-works-follow-the-newest-observation: a pull request's works follow its declarations and its newest block, never an older one

**Decision.** The `part-of` relations an observation of a pull request records
with basis `observed` and locator `pull.json`, the joins its block's
`Histor-Work:` lines make and the commits it names, count only while the
newest observation of that pull request in the cut records them too. A
`--work` join a keep declared stays. A line of the newest block joins its work
only when the scope has recorded the work ([§DF-a-work-is-recorded-by-a-policy](a-work-is-recorded-by-a-policy.md#df-a-work-is-recorded-by-a-policy-a-work-is-recorded-only-by-a-record-that-retains-a-policy)) and
something besides the block ties it to the pull request: a declared join, or a
commit `part-of` both the pull request and the work. A line that fails is
reported as the gap `claim_unrecognized` on the pull request, naming the work
and why, and joins nothing, so the PR block no longer prints it. A keep of a
pull request whose observation equals an older one, after a newer one
differed, appends again, so the newest observation is the forge's latest
answer. [§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) [§FS-keep.4](../../../requirements.md#4-one-call-one-record) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** Relations only accumulate, so one kept description whose block named
another work joined the pull request to it for good. A person or an agent
that edited the block, or copied another pull request's block, put a second
plan's work, sessions, models, reviewed head and cost into this pull
request's answer, which still said `complete`. Its head became a head of the
other work, so the other plan's own pull request turned `partial`. Restoring
the description changed nothing: the old join stayed, and the wiring that
splices the block from the answer wrote the foreign work back. A forged id
that no record names was joined the same way. The block is a claim the forge
carries, not evidence that a work made the pull request: the evidence is a
declared join or a commit of the work in the pull request. Reading the
newest observation's claims and checking them against that evidence keeps
the one claim that matters, the block histor itself splices, and turns any
other into a named gap that the next splice and keep clear. Head grading
already follows the newest observation ([§DF-pr-head-is-a-head](pr-head-is-a-head.md#df-pr-head-is-a-head-a-pull-requests-head-is-a-head-of-every-work-it-is-part-of)), and an
observation equal to an older one was a `noop` that left a superseded
observation newest, which made a restored description impossible to record.

**Alternatives.** Refusing to keep a description whose block histor did not
splice was rejected: the forge's description is what the keep observes, and
refusing it would lose the head, state and landing with it. Dropping the
block joins altogether was rejected: a pull request kept without `--work` is
joined to its work by its block, and its commits then corroborate it.
Accepting a line whose work the scope records but nothing ties to the pull
request was rejected: that is the copied block of a sibling plan, the case
that misattributed.
