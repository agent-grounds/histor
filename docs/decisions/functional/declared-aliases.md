# DF-declared-aliases: a forge repository is an alias the owner declares

**Decision.** A `pr:` target belongs to the scope whose `[repositories.*]`
block lists its `<host>/<owner>/<repo>` in `aliases`, and only that
declaration makes it so. `init --repo DIR` enrolls the checkout with no
aliases and reads none of its remotes. A forge target no authorized scope
declares is `ownership_unknown`, exit 1, and `detail` names the forge
repository and the key that declares it: `no authorized scope declares
forge.example/acme/app: add "forge.example/acme/app" to the aliases of its
[repositories.<name>] block in the scope file`.
[§FS-scope-file.5](../../../requirements.md#5-ownership)
[§FS-init.1](../../../requirements.md#1-what-it-creates)

**Why.** A checkout's remote is configuration of the moment: `origin` may
be a fork, a mirror or a URL that later moves, while ownership comes only
from explicit declarations and forks stay distinct. Reading it would let a
remote's spelling decide who owns a pull request. The refusal was right but
said only "the target", so the caller had nothing to search for; naming the
alias and the key keeps the fix one edit away, as
[§DF-selector-hints](selector-hints.md#df-selector-hints-a-malformed-selector-names-the-form-it-came-closest-to)
does for a selector.

**Alternatives.** Having init copy the `origin` URL into `aliases` was
rejected: it would declare a fork's pull requests as the upstream's, and
init writes only what it was told. An `init --alias` option was rejected as
surface the scope file already gives.
