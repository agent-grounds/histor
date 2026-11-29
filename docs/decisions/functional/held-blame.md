# DF-held-blame: a line query by logical repository blames the held revision

**Decision (D24).** `trace --repo REPO-ID --rev GIT-ID line:…` needs no
checkout. Trace unbundles the repository's held bundles into a scratch
repository under the vault's `tmp/`, fetching a thin bundle's prerequisites
from a supplied `--code-base`, blames there, and removes the scratch
repository. Nothing else is written. A revision the held bytes cannot
materialize leaves the resolver `unsupported`; the query then seeds that
revision itself, so a held revision answers `partial` and names its work
rather than `no_record` (D39,
[§DF-held-is-an-answer](held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer)).
[§FS-trace.10](../../../requirements.md#10-resolving-the-query) [§FS-identifiers.5](../../../requirements.md#5-repository-context)

**Why.** The headline question is "where did this line come from" asked of
the retained bytes, after the checkout is gone. Answering only from a
checkout made custody of the revision useless to the line resolver, and
answering `unsupported` while the bundle sat in the vault was wrong. Blaming
the held revision reaches the same commits the checkout reaches, because a
bundle carries the revision's whole history, or names the base a custodian
keeps. The scratch repository is the one place git can blame, and removing it
keeps trace a reader: the vault's records, objects and derived files are
untouched. `--code-base` is the option `restore` and `verify` already take for
the same bytes, so the surface grows by a flag that means one thing
everywhere. Without the base, the revision's own record is still held, so the
answer says what it holds and why the lines stay unblamed (the coverage
reason names `--code-base` when a needed commit was in none), instead of
reading as "histor knows nothing".
