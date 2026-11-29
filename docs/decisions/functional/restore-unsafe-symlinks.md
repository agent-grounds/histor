# DF-restore-unsafe-symlinks: restore omits an unsafe symlink and continues

**Decision (D11).** Restore never refuses over an absolute or escaping
symlink. It writes no link, records the link's recovery-tree path and its link
text in `manifest.json`'s `omitted` list with reason `unsafe_symlink`, and
exports everything else, with or without `--allow-partial`. Escaping means
resolving outside the root the entry was captured under, so a link is judged
the same in `workspace/observations/` and in `workspace/latest/`. The
resolution follows the capture's own links, as the kernel would follow the
restored ones, so a link that climbs through a held `up -> ..` is judged where
it lands, not by counting `..` in its text; a root a disposal contains is
resolved at its place under the disposal. A link that does not resolve within
40 links, Linux's limit, is unsafe.
[§FS-restore.2](../../../requirements.md#2-layout) [§FS-restore.3](../../../requirements.md#3-publication)

**Why.** Capture holds a symlink as its link text, whatever it points at, and
the vault is append-only: a disposal that held such a link would otherwise
leave every byte of its work unrestorable for good. The link text is the held
answer; writing it as a live link is what is unsafe, so restore keeps the text
in the manifest and leaves recreating the link to the reader.

**Why resolve rather than count.** Counting `..` in the link text alone lets
a link escape through another held link: `up -> sub/up` and `sub/up -> ..`
both stay inside, yet `up/up/../../etc/hostname` read back from the restore
is the host's file. Only the capture's links are followed, since they are all
that restore writes; a component no held link names is a plain directory.
