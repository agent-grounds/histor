# AR-git: git through its command line, never into the source

`src/git/` reaches git only through the `git` executable. [§FS-refusals.2](../../requirements.md#2-five-refusals)

| File | Holds | Realizes |
|---|---|---|
| `cli.rs` | One runner for every git call: a controlled environment with system, global and environment config ignored, replace objects and grafts off, `LC_ALL=C`; argument vectors, never a shell. One read alone takes the calling git's configuration: the comment string the commit-msg hook reads as that git does. | [§FS-trace.8](../../requirements.md#8-projection-stability) [§FS-hook.1](../../requirements.md#1-commit-msg) |
| `revision.rs` | Revision capture for `keep` and `hook pre-push`: resolving full oids, roles, the `--supersedes` pairing and ref-update tuples. | [§FS-revisions](../../requirements.md#fs-revisions-reviewed-produced-and-superseded-code-is-held) [§FS-hook.2](../../requirements.md#2-pre-push) |
| `landing.rs` | How a merged pull request landed: its merge style, read by pairing the pull request's commits with the rebase copies, or proving a squash, whatever the base did, and the commits that land it. | [§FS-revisions.7](../../requirements.md#7-branches-stacks-merge-styles) |
| `bundle.rs` | Custodian base choice, the scratch bare repository with read-only alternates, bundle creation and verification in a clean repository. | [§FS-revisions.5](../../requirements.md#5-choosing-a-base) [§FS-revisions.6](../../requirements.md#6-constructing-a-bundle) |
| `blame.rs` | The `git-blame-v1` line resolver, with the checkout's blame settings held at git's defaults. | [§FS-trace.8](../../requirements.md#8-projection-stability) |

Against a source repository histor runs only reading commands: no fetch, no
ref update, no configuration write. Everything that writes happens in a
scratch repository under the vault's `tmp/`.
