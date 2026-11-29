# DF-forge-query: an online pull request is asked of the forge's GraphQL API

**Decision (E2E-22).** Without `--from-json`, `keep pr:…` runs
`gh api graphql --hostname HOST` with one query that selects exactly the
fields the observation keeps, by the names `gh pr view --json` uses, and holds
the pull request object gh prints (`--jq .data.repository.pullRequest`)
byte-for-byte as `pull.json`. A `gh` failure, or a `null` pull request, is
`source_unavailable`. [§FS-sources.6](../../../requirements.md#6-forge) [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles)

**Why.** `gh pr view --json` checks its field list against the installed gh
before any request: gh 2.45 has no `baseRefOid`, so every online keep failed
although the forge knows the field. The GraphQL schema is the forge's own and
does not move with the gh release, so one query keeps the base oid that
[§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) requires on every gh that has `gh api`. The selection uses the
`pr view` field names, so a `--from-json` file and an online observation are
read by the same code, and the same question still gives the same bytes.

**Alternatives.** Dropping `baseRefOid` from the `pr view` list was rejected:
the observation would lose the base oid. Retrying without the field when gh
refuses it was rejected: two code paths, and a held observation whose fields
depend on the gh release. Calling the REST API was rejected: its object has
another shape, so `--from-json` and online observations would differ.
