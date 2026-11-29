# DF-observed-refs: a revision records the refs it was observed under

**Decision (E2E-43, D43).** A revision's node carries `observed_on`, the full
ref names histor saw its oid under: the ref a `keep --repo R REF` target
resolves through, the remote refs whose heads the pre-push hook keeps, and
`refs/heads/<base>` for each commit a merged pull request lands. The names are
part of the item's identity, and trace shows the union over the records it
reaches. [§FS-revisions.7](../../../requirements.md#7-branches-stacks-merge-styles) [§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)

**Why.** Release-only work must read as "observed on release/1, no landing
observed on main". Without the ref a keep was asked by, a revision answers
complete with no branch facts at all, and the only witness of where it lived
is a ref that may move or vanish. The name is a fact of the keep itself, so it
is recorded in the same append and needs no later read of the repository; a
missing name on main is then the absence the answer reports. Putting the names
in the identity keeps a second observation under another ref from being folded
into the first.

**Alternatives.** Computing branch containment at trace time was rejected: it
reads a repository that may have moved, an unheld window. Recording every ref
that contains the oid at keep time was rejected for now: it widens the keep to
a scan of all refs and their history, and anything beyond the names an oid was
observed under waits for RM-phase-2.
