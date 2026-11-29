# DF-pr-title: a pull request's node names its title

**Decision (E2E r2).** The forge query asks for the pull request's `title`
beside its body, the observation holds it in `pull.json` and records it in
the item row, and the pull request's trace node carries it as `title`, the
forge's text as given, `null` when the forge gave none (a `--from-json` file
without the field, or an observation kept before this decision).
[§FS-sources.6](../../../requirements.md#6-forge) [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles)

**Why.** Someone asking what happened in a pull request first asks what it
was. The body was already held, but the title, the one line that names the
change, was neither asked of the forge nor shown, so the answer named the
pull request only by number. The title is a fact of the same observation, so
showing it reads nothing new and keeps the answer reproducible: the same
held observation gives the same node.

**Alternatives.** Showing the body on the node was rejected: it is long, may
carry the PR block, and stays in the held `pull.json`. Leaving the title to
`show --raw` was rejected: the trace is the answer, and its text line names
everything else about the node. Fetching the title at trace time was
rejected: trace never asks the forge, and a later rename would change the
answer to the same question.
