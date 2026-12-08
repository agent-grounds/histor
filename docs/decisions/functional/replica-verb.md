# DF-replica-verb: `replica` is a thirteenth verb, in the one binary

**Decision (agora histor-server, V-A08).** Histor gains one verb, `replica`,
whose subcommands are the home's and the origin's sides of the custody copy.
It is a recorded exception to [§DF-small-surface](small-surface.md#df-small-surface-the-smallest-option-set-plus-one): the twelve phase-1 verbs keep
their contracts, and gain only what a replica epoch and its erasures need, as
`verify`, `keep`, `reindex`, `restore --scope-image` and the scope file's
`[replica]` table state them. Records from another
machine enter a vault through the store's one append path, never beside it.
[§FS-cli.1](../../../requirements.md#1-the-verbs) [§FS-replica](../../../requirements.md#fs-replica-custody-copies-at-an-enrolled-home)

**Why.**

- **One binary, one pin.** The origin, the home and the host's audit run the
  same build, so one digest pins all three. A separate receiver binary would
  need a second pin and a second release to keep in step with the first.
- **A library split gains no safety.** A `[lib]` crate that a small receiver
  links shares every line of code that matters with the full binary; the
  receiver would be no smaller where it parses what an agent chose.
- **Scripts cannot admit through the one append function.** Admission that
  writes vault files from outside histor would bypass the rule that only the
  store writes `HEAD` ([§FS-append.1](../../../requirements.md#1-order)), and with it the ordering and staging
  rules every vault relies on.
- **Subcommands are operations, not authority.** `receive` and
  `erase-confirm` refuse an origin vault, but that only guards against a
  mistake: an agent that can write vault files is not stopped by a verb it
  does not run. What a subcommand may do comes from the account that runs it
  and the conditions of [§FS-privacy.3](../../../requirements.md#3-what-histor-never-takes).

**Rejected.** A separate receiver binary or script that writes vault files
itself: two pins, and admission outside the append path.
