# DF-receipt-lists-omissions: a receipt lists what it left out

**Decision.** Every `histor.result.v1` carries `omitted`: the appended or
matched record body's `omitted` rows, unchanged, with the same tree paths. The
held paths stay behind the items' `tree`, which `histor show <tree> --json`
lists with mode, size and SHA-256. A disposal caller therefore checks its
inventory against the receipt file plus one read of the vault.
[§FS-output.3](../../../requirements.md#3-historresultv1) [§FS-workspace.2](../../../requirements.md#2-disposal)

**Why.** Before this, a held disposal receipt said nothing about what it
dropped: omissions sat two reads behind the record, in its body, so step 3 of
the caller's sequence could not be done from the receipt, and an authored file
taken for a cache or a secret went unnoticed. Omissions are few, since a cache
directory is one row however many files it holds, so they belong in the
receipt; held entries can be many, so the receipt names their tree, as git
names a tree, and one read lists it. The rows repeat the body's, so the
receipt and `show` never disagree, and a record with nothing omitted lists
`[]`.
