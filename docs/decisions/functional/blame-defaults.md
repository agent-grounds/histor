# DF-blame-defaults: a line is blamed with git's defaults, whatever the checkout configures

**Decision.** `git-blame-v1` runs with every setting that can move a line's
attribution held at Git 2.43.0's default: the runner drops
`GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_COUNT` for every git call, as it
already drops system and global configuration, and the blame itself passes
`--no-ignore-revs-file`, `--no-textconv` and `--indent-heuristic`, so the
checkout's `blame.ignoreRevsFile`, textconv drivers and
`diff.indentHeuristic` never reach it. No option, field or code is added.
[§FS-trace.8](../../../requirements.md#8-projection-stability) [§FS-trace.10](../../../requirements.md#10-resolving-the-query)

**Why.** A line answer must be the same bytes from any checkout, from the
vault's scratch repository and after the checkout is gone
([§DF-held-blame](held-blame.md#df-held-blame-a-line-query-by-logical-repository-blames-the-held-revision)).
Ignoring only system and global configuration left the repository's own
`.git/config` and the caller's environment free to name revisions to skip or
to change the diff, so the same question blamed a different commit in one
checkout than in another. Git cannot be told to skip a repository's
configuration, but blame reads only a few settings that change who a line is
attributed to, and each has a command-line form that wins over configuration:
an empty `-c blame.ignoreRevsFile=` does not clear the list (git sorts it),
`--no-ignore-revs-file` does. Pinning those keeps the resolver a plain git
command, the smallest surface that makes the answer reproducible. Names,
dates and mailmap entries also follow configuration, but trace reads only the
commit and line of each porcelain row.
