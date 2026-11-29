# DF-push-fast-forward: a fast-forward push keeps nothing

**Decision (D50).** The pre-push hook keeps a remote head only when the push
deletes it or replaces it: a tuple whose remote oid is a commit and an
ancestor of the local oid is a fast-forward, and nothing is kept for it. A
replaced annotated tag is always kept, since the new tag does not reach the
old tag object. Objects missing locally still refuse or warn as before.
[§FS-hook.2](../../../requirements.md#2-pre-push)

**Why.** `superseded` means the code left the ref. After a fast-forward the
old head is still on the branch, reachable from the new one, so labeling it
superseded is false, and holding a bundle of every previous tip on every
ordinary push grows the vault without holding anything the remote lost.
`git merge-base --is-ancestor` is git's own test for a fast-forward, so the
rule follows git and adds no option.
