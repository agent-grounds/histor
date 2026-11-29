# DF-selector-hints: a malformed selector names the form it came closest to

**Decision.** A selector that parses as no form is refused with the form it
came closest to in its `detail`. Colon-less hex of 4 or more digits is a git
id and gets the same refusal `git:<hex>` gets ("git id abbreviated below 12
hex digits", "must be lowercase hex", "longer than 64"). Any other colon-less
text is shown as lines: `not a selector: "f"; lines are line:f:<start>[-<end>]`.
A lowercase word before the first `:` that is no selector type, where the
text is no line shorthand either, is named as an unknown type with the list
of types. `candidates` stays empty.
[§FS-identifiers.2](../../../requirements.md#2-parsing)

**Why.** "not a selector" alone sent callers hunting: a ten-digit git
abbreviation, which `keep --repo` accepts because its target is a git
revision ([§FS-keep.2](../../../requirements.md#2-targets)), was refused by
`link` and `trace` with no word about the twelve-digit minimum of
[§FS-identifiers.3](../../../requirements.md#3-abbreviation); a file name was
refused with no word about `line:`; and an unknown type before a colon was
refused as a bad line range. The cutoff of 4 digits follows git, whose
shortest abbreviation is 4: shorter hex such as `f` is far likelier a file
name than an id.

**Alternatives.** Listing the hinted forms as `candidates` was rejected:
candidates are values to retry with
([§DF-error-candidates](error-candidates.md#df-error-candidates-candidates-are-for-the-selector-alone)),
and `line:f:<start>` is a template, not a selector. Resolving a short bare
prefix as `keep` does was rejected: a selector abbreviates to 12 digits so
that the same question names the same entity as the store grows. Giving both
hints for every colon-less word was rejected as noise for the common cases.
