# DF-squash-trailers: a trailer left in the body moves into the trailer block

**Decision.** When the commit-msg hook appends the bound work's trailer, it
first takes every well-formed `Histor-Work:` line out of the message's body,
the paragraphs between the subject and the last one, and adds each to the
trailer block with `git interpret-trailers --if-exists addIfDifferent`,
as it adds the bound work's. A paragraph left empty goes with its blank line.
The subject, the last paragraph, a malformed value and an unbound message
stay as written. [§FS-hook.1](../../../requirements.md#1-commit-msg)

**Why.** A `squash` in `git rebase -i` concatenates the messages, so the
earlier commit's trailer ends up in the body, where git parses no trailer,
and the squashed commit would join only the last commit's work
([§FS-revisions.8](../../../requirements.md#8-links-in-commits-and-pull-requests) item 4). The lines that
work produced would then answer `partial` without it. Joining by git's
parsed trailers stays as it is, so a reader and git agree on what a commit
names; the hook instead puts the line where git reads it, as the covered
backport keeps both works' trailers in one block. The squash itself skips
commit-msg, so the move happens in its covered form: `rebase --exec 'git
commit --amend --no-edit'`, or an amend of the squashed commit. The cost is
that a body line quoting a well-formed trailer, as prose about histor might,
becomes a trailer when amended under a binding.
