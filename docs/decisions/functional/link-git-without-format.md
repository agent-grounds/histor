# DF-link-git-without-format: forty digits without a format name a held SHA-256 commit before a SHA-1 oid

**Decision.** Without `--repo`, `link` reads `git:<40 hex>` as `log` and
`trace` read it: among the retained ids first, where it is a whole SHA-1 id or
the first 40 digits of a SHA-256 one. The one id it matches is the endpoint,
several are `selector_ambiguous`, and only 40 digits that match no retained id
are taken as the SHA-1 oid `git:sha1:<hex>`. `git:<64 hex>` is the SHA-256 oid
as written, and `git:sha1:` and `git:sha256:` ids keep their format.
[§FS-link](../../../requirements.md#fs-link-declare-a-missing-association) item 2

**Why.** `git:<hex>` takes the repository's format ([§FS-identifiers.1](../../../requirements.md#1-grammar)), and
in a SHA-256 repository 40 digits are an abbreviation. Taken by their length
alone as a SHA-1 oid, a link declared a relation on an entity no repository
holds, and that phantom then made every abbreviation of the real commit, the
one `log` had just resolved the same 40 digits to, ambiguous. Resolving as
`log` does means one spelling names one entity in every verb
([§FS-log.1](../../../requirements.md#1-selection)).

**Why SHA-1 when nothing matches.** A link may name a commit no record holds
yet, and in a SHA-1 repository 40 digits are its full oid; refusing them would
make every such link need `--repo`. A SHA-256 commit nothing holds yet still
needs its 64 digits, or `--repo` to resolve an abbreviation.
