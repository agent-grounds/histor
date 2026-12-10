# DF-linked-transcript-is-held: a transcript reached through a symbolic link is held with the bytes it leads to

**Decision.** A located session transcript whose path is a symbolic link
that resolves to a regular file is held: its bytes are those of the file
the link resolves to when histor locates it, read through no link put in
that file's place afterwards, and recorded at `<harness>/<file name>`, the
name the transcript was located by. The directory beside it is the one
beside the located path. A target replaced by a link after it was located
refuses `inventory_changed`, as any source file replaced by a link does.
[§FS-sources.3](../../../requirements.md#3-sessions-in-phase-1)

**Why.** histor already judges a located transcript as its links resolve:
a secrets file behind one is never taken
([§DF-secret-transcript-is-not-taken](secret-transcript-is-not-taken.md#df-secret-transcript-is-not-taken-a-transcript-that-is-a-secrets-file-is-never-taken)), and a FIFO or a directory
behind one is never opened
([§DF-special-transcript-is-not-opened](special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened)), so a regular file behind
one is the transcript. Staging then opened the located path refusing every
link, so one linked transcript, as a harness store moved and linked back,
refused the whole `keep --all` of its scope with `inventory_changed`, on
every run, though nothing had changed. Resolving the path once, when it is
located, keeps the guard that refusal served: what is staged is the file
that was judged, and a link put in its place later is still refused.
