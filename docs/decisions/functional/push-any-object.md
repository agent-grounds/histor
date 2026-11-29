# DF-push-any-object: a pushed head is kept whatever object it is

**Decision (E2E r3).** The pre-push hook keeps a replaced or deleted remote
head as the object the remote named even when it does not peel to a commit:
an annotated tag on a blob or a tree, a tree or a blob. Its bundle's head is
that object, self-contained, and it carries no commit. Only a head whose
objects the repository lacks refuses or warns.
[§FS-hook.2](../../../requirements.md#2-pre-push)

**Why.** A ref may name any object, git pushes and deletes such refs, and
`git bundle` holds them. Refusing them as missing told the pusher the
repository lacked an object it had and advised a fetch that changed
nothing, so the push could not proceed under `refuse` at all. Holding the
object as git bundles it keeps the remote's loss held with no new item kind
and no option; a `keep` target still peels to a commit, since only a push
can take such a head off a remote.
