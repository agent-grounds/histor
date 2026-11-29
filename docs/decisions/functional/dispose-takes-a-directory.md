# DF-dispose-takes-a-directory: a disposal refuses a path that is not a directory

**Decision.** `keep --dispose DIR` checks DIR once it is resolved: a path
that is not a directory, a file or a link to one included, is `usage`, exit
2, before any scope is resolved and before a byte is read. A path that does
not exist stays `bytes_missing`, exit 1. [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** A disposal holds a boundary, and a boundary is a directory. Without
the check a file fell through to ownership, whose probe asks which scope owns
a directory, and the refusal said `ownership_unknown` although the scope owns
the worktree that holds the file: the caller hunted in the scope file for a
mistake on the command line. Naming the argument as the problem adds no
code and no option: it is the usage error every other malformed argument of
`keep` already is ([§FS-keep.3](../../../requirements.md#3-roles-and-options)).
