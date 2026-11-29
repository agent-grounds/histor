# DF-restore-workspace-base: a restored disposal names the commit its files apply to

**Decision.** `manifest.json` carries a `workspaces` list with one row
`{path, record, repo_key, head, prefix}` per reached disposal: the
recovery-tree directory of its observation, the disposal's record, the
repo-key of its repository, its workspace item's `head`, the commit its
uncommitted files and deleted paths apply to, and its `prefix`, where the
boundary sits in that commit's tree (`prefix_b64` when not UTF-8). When
`workspace/latest/` is laid out from a disposal, a second row names the same
commit and prefix for `workspace/latest`. The row
is written whether or not `repo/` holds the commit; `repo/` is left as
materialized, its `HEAD` untouched.
[§FS-restore.2](../../../requirements.md#2-layout)

**Why.** A disposal records its files as a difference from `head`
([§FS-workspace.2](../../../requirements.md#2-disposal) item 3), so without the base the exported files and the
`deleted` rows cannot be put back together: `repo/` holds several commits,
the produced revisions among them, and nothing said which one the worktree
stood on. Naming the commit in the manifest is the smallest addition that
rebuilds the worktree from the recovery tree alone, as
`git worktree add DIR HEAD-OID` followed by the deleted rows and the files.
Checking the commit out in `repo/` instead would only mark the latest, would
need a choice when several disposals reach one repository, and could not
name a base that `repo/` does not hold, such as one a remote-tracking ref
already keeps.
