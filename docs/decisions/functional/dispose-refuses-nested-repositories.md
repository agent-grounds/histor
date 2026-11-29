# DF-dispose-refuses-nested-repositories: a disposal refuses a nested repository

**Decision.** A directory in a disposal's boundary that holds a `.git`
directory is a nested repository, and a disposal refuses it with
`ownership_unknown`, exit 1, before anything is appended: whether git lists it
untracked or ignored, and whether or not a git worktree surrounds the
boundary. A nested repository inside a `rebuildable-cache` omission goes with
that omission, and one inside a contained rhei root follows the root's
inventory ([§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps)). [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** The walk skipped every `.git` directory, so a repository cloned or
initialized under an ignored `scratch/` directory had its working files held
and its commits silently dropped, yet the receipt said held with nothing in
`omitted`; after `git worktree remove` a commit made only there existed
nowhere. Its commits belong to another repository, which neither the
worktree's HEAD and local tips ([§DF-dispose-holds-head](dispose-holds-head.md#df-dispose-holds-head-a-disposal-holds-the-commits-only-head-or-a-local-branch-keeps)) nor its ignore rules
([§DF-git-decides-authored](git-decides-authored.md#df-git-decides-authored-git-decides-what-a-disposal-holds)) speak for. Git draws the same line: `status` stops
at a nested repository and `clean` will not delete one without being forced
twice. Refusing, as an untracked nested repository already refused, keeps one
rule for both and opens no unheld window; holding the `.git` bytes, or
omitting them with a reason, would answer held for a repository no scope
declared. The caller pushes, moves or disposes the nested repository first.
