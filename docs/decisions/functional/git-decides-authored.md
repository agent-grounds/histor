# DF-git-decides-authored: git decides what a disposal holds

**Decision.** In a git worktree, a disposal holds every tracked change and
every untracked, not ignored file, whatever its directory or name. A path is
a `rebuildable-cache` omission only when git ignores it and it lies in a cache
directory (`target`, `node_modules`, `build`, `dist` and the like); a file's
own name never makes it a cache. Secrets files are known by their whole name,
not by a substring. Outside a git worktree, a cache directory is known by its
name alone. [§FS-workspace.2](../../../requirements.md#2-disposal) [§FS-privacy.3](../../../requirements.md#3-what-histor-never-takes)

**Why.** A held receipt licenses deletion, so every authored byte the caller
loses must be one the receipt says was left out on purpose. Matching any path
component dropped `lib/build/mod.rs`, a script named `build`, notes under
`docs/dist/` and a source file named `credentials.rs`, yet answered held.
Git already records what a project treats as authored: its ignore rules. The
cache list then only narrows ignored paths to those that are rebuildable, so
an ignored note outside a cache directory is still held, and nothing new is
configured.
