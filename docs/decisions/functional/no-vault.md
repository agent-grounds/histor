# DF-no-vault: a directory without VAULT_FORMAT or HEAD is no vault

**Decision.** A directory is a vault when it holds `VAULT_FORMAT` or `HEAD`,
the test `init` already applies before it creates one. A path that holds
neither, an empty directory included, is no vault: `verify`, `log` and every
other verb report `scope_unknown` "no vault at", exit 1, exactly as for a
path that does not exist. `unsupported_version` stays for a vault whose
`VAULT_FORMAT` names another version or is missing beside a `HEAD`.
[§FS-vault.1](../../../requirements.md#1-layout)
[§FS-cli.3](../../../requirements.md#3-which-scopes-a-call-may-see)

**Why.** `--store` on an empty directory, such as a replica not yet copied,
was reported as `unsupported_version`, which sends the caller looking for a
format migration that does not exist, and `verify` and `log` worded it
differently. The caller's question is "where is the vault", the one a
missing path already answers. This follows git, which says "not a git
repository" for a directory without its marker files rather than naming a
format. Keeping `HEAD` as a marker means a vault that lost only its
`VAULT_FORMAT` is still verified as damaged, never hidden as absent.

**Alternatives.** `VAULT_FORMAT` alone as the marker was rejected: it would
report a vault with a chain but no format file as missing, hiding damage that
`verify` exists to find, and would disagree with `init`'s test. A separate
code for an empty directory was rejected for the reason in
[§DF-scope-unknown](scope-unknown.md#df-scope-unknown-an-unknown-name-is-a-usage-error-a-missing-vault-is-not): the caller's answer is the same.
