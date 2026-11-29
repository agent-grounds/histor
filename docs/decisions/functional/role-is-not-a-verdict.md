# DF-role-is-not-a-verdict: a review recorded by role has no verdict

**Decision (E2E round 2).** `keep GIT --as reviewed --review R` writes, besides
the `reviews` relation and the `reviewed-code` row, a review row
`{review_id, reviewed_oid, verdict, landed_oid}` in the body's
`details.reviews`, with `review_id` the review's selector, `reviewed_oid` the
target, and `verdict` and `landed_oid` `null`. Trace lists it, so the answer
shows that a review of the commit happened and that no verdict is retained.
The `reviewed-code` row keeps grading custody of the reviewed commit: it is
`present`, and the answer can be `complete`, whatever the verdict. Approval
is read from a review row's verdict, and `null` is never approval.
[§FS-revisions.1](../../../requirements.md#1-roles) [§FS-trace.5](../../../requirements.md#5-json)

**Why.** The design says a role alone is never approval, yet nothing wrote a
review row, so a keep by role answered `reviewed-code present`, `complete`,
and showed no review at all: a rejected or abandoned review read exactly like
an approved one, and nothing in the answer said where a verdict would come
from. The row follows from what the call already records, adds no option,
state or gap code, and a repeat keep returns the same receipt.

**Alternatives.** A gap for an unknown verdict was rejected: no phase-1 source
retains a verdict, so every reviewed answer would stay `partial` and
`--require-complete` could never pass. Taking a verdict from the caller was
rejected: it would turn a declaration into approval, the thing the rule
forbids. Reading verdicts from rhei review evidence is left to a source that
retains them.
