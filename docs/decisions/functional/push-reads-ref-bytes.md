# DF-push-reads-ref-bytes: the pre-push hook reads its tuples as git's bytes

**Decision.** The pre-push hook reads git's ref-update tuples as bytes. Only
the two oids must be ASCII hex; a ref name may hold any byte git allows in
one, from 0x80 up included, so a name that is not UTF-8 never stops the
push. A kept head records such a name in its `observed_on` read as UTF-8,
each invalid byte sequence replaced by U+FFFD, the form `keep` and a
disposal already record when they read a ref name from git.
[§FS-hook.2](../../../requirements.md#2-pre-push) item 2 [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) item 2

**Why.** The hook refused stdin that was not UTF-8 as a usage error, exit 2,
before it asked whether any scope enrolls the repository. So pushing a branch
whose name git accepts stopped every push that named it: in a repository no
scope enrolls, which is not histor's ([§FS-hook.2](../../../requirements.md#2-pre-push) item 4), and for a new branch that
replaces nothing. The oids are what the hook keeps; a ref name only says
where a kept head was observed, so reading it lossily loses no custody, and
it matches what every other ref name in a record already is.
