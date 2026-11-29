# DF-restore-forge: a held forge observation restores under forge/

**Decision.** A tree entry of kind `forge`, such as a pull request's
`pull.json`, is exported as `forge/<sha256>.json`, named by the SHA-256 of its
exact bytes, with a manifest row like any other placed entry. Every entry kind
has a place, so restore never drops a held entry without a file or an omitted
row. [§FS-restore.2](../../../requirements.md#2-layout) [§FS-restore.1](../../../requirements.md#1-forms)

**Why.** Anything held is an answer
([§DF-restore-held-bytes](restore-held-bytes.md#df-restore-held-bytes-restore-exports-what-is-held-with-or-without-a-work)):
a pull request's observation carries its body, work reference and landing
facts, and trace lists it as present, so an export without it would publish a
tree that silently lacks held bytes. One more hash-named directory follows the
layout's existing rule
([§DF-hash-named-restore](hash-named-restore.md#df-hash-named-restore-restored-files-are-named-by-their-own-hashes))
instead of inventing a new one.
