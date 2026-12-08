# DF-small-surface: the smallest option set, plus one

**Decision (D04).** The command line is the smaller of the proposed surfaces,
plus `keep --supersedes`. [§FS-cli.7](../../../requirements.md#7-what-is-not-there)

| Verb | Decision |
|---|---|
| keep | Add `--supersedes GIT-ID`; `--all` works on one scope per call; `--dry-run` with `--publish-witness` is a usage error. |
| link | Seven relation types; no `for-matter`, since a work joins a matter with `part-of`. |
| trace | No `--projection` flag; projection `1.0` is fixed and appears in every output. |
| log | No `--kind`: filter the JSON with jq, which reads and never verifies. |
| verify | No `--all-scopes`, `--witness-online` or `--strict-index`; verify reads local files only. |
| format | `--json` is short for `--format json`, and both together are a usage error; `--format pr` is trace's only. |
| erase | Reason codes `owner_request` (default), `secret_exposure`, `privacy_removal`, `retention_request`. |

[§FS-keep](../../../requirements.md#fs-keep-hold-targets-durably) [§FS-link](../../../requirements.md#fs-link-declare-a-missing-association) [§FS-trace.8](../../../requirements.md#8-projection-stability) [§FS-log](../../../requirements.md#fs-log-the-records-newest-first) [§FS-verify](../../../requirements.md#fs-verify-check-a-vault-locally) [§FS-erase](../../../requirements.md#fs-erase-container-aware-erasure-with-a-tombstone)

**Why.** Every dropped option is either expressible with what remains or had
exactly one legal value in v1. `--supersedes` is the exception because it is
the one option that changes what a single append can guarantee.
[§DF-review-start-custody](review-start-custody.md#df-review-start-custody-reviewed-code-is-held-from-the-start-of-its-review)

The one verb added since, `replica`, is a recorded exception to this
decision: [§DF-replica-verb](replica-verb.md#df-replica-verb-replica-is-a-thirteenth-verb-in-the-one-binary).
