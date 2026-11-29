# DF-custodian-tips: custodian tips are read where the custodian holds them

**Decision.** A thin bundle's base comes from the tips the custodian holds.
With a `locator`, histor lists the custodian's refs there with
`git ls-remote`, which only reads; the checkout's own branch of the same name
is never consulted. A tip the checkout lacks yields no base, and an
unreachable locator yields no tips, so the bundle is self-contained. Without a
`locator`, the repository itself is the custodian and its refs are read.
[§FS-revisions.5](../../../requirements.md#5-choosing-a-base) [§DF-thin-bundles](thin-bundles.md#df-thin-bundles-bundles-are-self-contained-unless-a-custodian-retains-the-base)

**Why.** A checkout's `main` may hold commits that were never pushed. A base
chosen there names a prerequisite no custodian retains, so a clone of the
custodian cannot restore the bundle while the receipt still says it is held.
Reading the custodian keeps the promise the declaration makes, and falling
back to self-contained when it cannot be read costs bytes, never recovery.
