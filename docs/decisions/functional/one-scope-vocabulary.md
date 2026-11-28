# DF-one-scope-vocabulary: one scope file, with no one-value settings

**Decision (D03).** A scope's declarations live in one file,
`~/.config/histor/scopes/<name>.toml`, in one vocabulary. It has no
`[work] nested_binding`, spells sessions as `sessions = "accounting"`, lists
`accounting-transcripts` explicitly among the required coverage, and has no
`retirement-inventory`, no `rhei_require_prompts` and no custodian `remote`.
[§FS-scope-file](../../../requirements.md#fs-scope-file-one-owners-declarations)

**Why.** A setting with one legal value is noise: R1 has one binding behavior
([§DF-explicit-binding](explicit-binding.md#df-explicit-binding-a-work-is-bound-explicitly-at-each-covered-launch)). `rhei_require_prompts` duplicates the `rhei-prompts`
requirement, a custodian `remote` duplicates its `locator`, and a retirement
inventory belongs to phase 2 ([§DF-retirement-in-phase-2](retirement-in-phase-2.md#df-retirement-in-phase-2-retirement-archive-intake-waits-for-phase-2)).
