# DF-line-needs-repository: a line query with no checkout names its repository

**Decision.** Without a readable checkout, a line query blames only in the
held bytes of a logical repository, so it needs both `--repo REPO-ID|alias`
and `--rev GIT-ID`. Missing either, it is refused as `usage`, exit 2, with
`a line query without a readable checkout needs --repo <REPO-ID|alias> --rev <git-id>`.
A `--rev` alone never picks a repository, not even the scope's only one.
[§FS-identifiers.5](../../../requirements.md#5-repository-context) [§FS-trace.10](../../../requirements.md#10-resolving-the-query)

**Why.** The refusal used to say only "needs --rev", and a `--rev` alone
then answered as an unblamed revision: the coverage reason said no vault held
the repository while the same answer listed its bundle as present, and the
revision's own work stood in for the line's, though it never touched the
line. Naming the whole form sends the caller to the query that answers.
Defaulting to the scope's single repository would make the same question
change meaning, from an answer to a refusal, once a second repository is
enrolled, and would add a rule where the option already says it; refusing
keeps the surface at the one form
[§DF-held-blame](held-blame.md#df-held-blame-a-line-query-by-logical-repository-blames-the-held-revision)
gives.
