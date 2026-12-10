# DF-record-read-as-held: a root's record names what its held bytes name

**Decision.** histor reads a rhei root's invocation and start records as the
root's walk holds them, through no symbolic link. A record standing as a
link is held as the link, is no JSON object, and names no session, task or
start record, whatever the file it leads to says; its root's `accounting`
row counts it unreadable, as before. A record that is neither a regular file
nor a link, as a FIFO, is a `special-file` omission of the root and is never
opened, so no keep waits on it.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)
[§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps)

**Why.** The walk already held a linked record as its link and left a FIFO
out, and the accounting row was computed from those held bytes
([§DF-unreadable-invocation-is-reported](unreadable-invocation-is-reported.md#df-unreadable-invocation-is-reported-an-invocation-record-histor-cannot-read-is-reported-never-skipped)), but the readers that name a
root's sessions and find their start records opened each record by path. A
linked record was reported unreadable and still named a session that the
same keep held as the root's, from bytes the record never held; a FIFO made
every keep of the root, and every `keep --all` of its scope, wait forever
for a writer, which
[§DF-special-transcript-is-not-opened](special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened) already rules out for a
transcript. Reading what is held makes the session, its accounting row and
the capture agree.
