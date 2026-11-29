# DF-append-rebuilds-index: every append leaves the index current

**Decision (E2E r2).** Under the lock, after `HEAD` moves, an append leaves
`index/` and `refs/` built for the new `HEAD`. An index current at the old
`HEAD` moves to the new record; one that is stale, missing or inconsistent,
because a writer was killed between `HEAD` and the index or a file was edited
by hand, is rebuilt from the chain exactly as reindex rebuilds it.
`index_stale` names an `index/head` that is a record of the chain older than
`HEAD`. [§FS-append.1](../../../requirements.md#1-order) [§FS-verify.3](../../../requirements.md#3-findings)

**Why.** The index only followed an append when it was already current, so
one interruption after `HEAD` left it stale for every later keep, and verify
reported `index_stale` on each run until someone ran reindex by hand. The
append already holds the lock and walks the chain for its erasures, so
rebuilding there costs no new surface and no new verb, and the derived files
converge on what the authoritative history says without anyone asking.
Reindex stays for a vault nothing appends to.
