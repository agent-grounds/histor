# DF-squash-trailers: a trailer left in the body moves into the trailer block

**Decision.** When the commit-msg hook appends the bound work's trailer, it
first takes every well-formed `Histor-Work:` line out of the message where
git parses no trailer, and adds each to the trailer block with
`git interpret-trailers --if-exists addIfDifferent`, as it adds the bound
work's: one in the body, the paragraphs between the subject and the last
one, and one indented by exactly four spaces in a paragraph below the
subject indented so throughout, the last paragraph included. A paragraph
left empty goes with its blank line. The subject, any other line of the last
paragraph, a malformed value and an unbound message stay as written.
[§FS-hook.1](../../../requirements.md#1-commit-msg)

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

`git merge --squash` writes no commit; it quotes each squashed commit's
message, as `git log` prints it, indented by four spaces, so their trailers
sit where git parses none, the oldest commit's as the last paragraph. The
`git commit` that follows runs commit-msg, so the same move under a binding
joins the squash to the squashed works, as the covered rebase squash does,
with no new command. A paragraph indented throughout is the quoted form: a
trailer's continuation line, which follows an unindented trailer, stays
part of that trailer. Committed unbound, the hook changes nothing and the
squash joins none of those works.
