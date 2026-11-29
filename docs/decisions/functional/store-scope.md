# DF-store-scope: a write never lands in another scope's vault

**Decision.** A write (`begin`, `keep`, `link`, `erase`, `hook`) resolved to
a scope with a scope file compares that file's `scope_id` with the scope id
the vault's `HEAD` record carries, the one the new record would repeat. When
they differ the write is refused with `scope_mismatch`, exit 1, before it
reads a source or appends anything. Verify is not a write: it keeps reporting
each foreign record as a `scope_mismatch` finding.
[§FS-cli.2](../../../requirements.md#2-global-options)
[§FS-verify.2](../../../requirements.md#2-what-it-checks)

**Why.** `--store` names a vault directly, so a mistyped replica path can
point a scope at another scope's vault. Every append copies the scope id from
the chain it extends, so without the check the record is well formed, the
chain verifies, and one scope's bytes sit in the other's vault for good. That
breaks one vault per scope ([§FS-privacy.2](../../../requirements.md#2-ownership-and-isolation)
item 2), and a held record cannot be taken back except by erasure. Exit 1
follows [§DF-scope-unknown](scope-unknown.md#df-scope-unknown-an-unknown-name-is-a-usage-error-a-missing-vault-is-not):
the named vault is not the scope's, the same class as a vault that is missing
or moved, and a `--store` naming no vault at all is already exit 1. The code is
verify's finding for the same fact, so the two answers agree.

**Alternatives.** Comparing against the genesis record would walk the whole
chain on every write; `HEAD` is what the append extends, and a `HEAD` that
disagrees with its genesis is verify's to report. Refusing reads as well was
left out: a read changes nothing, and verify already reports the mismatch.
