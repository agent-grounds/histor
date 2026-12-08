# DF-vanished-root-file-is-omitted: a rhei root's file gone before it is read is omitted, not lost

**Decision (H4, narrows DF-loss-is-a-gap for rhei roots).** A file or
directory of a rhei root that the walk listed but that is gone when histor
reads it, at the walk or when it is staged under the lock, is named in the
record's `omitted` with reason `vanished` and held nowhere. It is not a loss:
it refuses nothing, needs no `--allow-loss`, and adds no `loss` gap. A file
that exists but cannot be read is still lost, and a disposal's boundary, a
session's tree and an archive stay strict.
[§FS-workspace.3](../../../requirements.md#3-loss) [§FS-append.1](../../../requirements.md#1-order) step 4

**Why.** A root is kept while its run is live: by the run's own keeps and by
the hourly `keep --all`. Rhei writes its records by writing a temporary file
and renaming it, and logs rotate, so a name the walk listed can be gone a
moment later. Each such name was `io_failed` or `inventory_changed`, and
either refused the whole call: one temporary file in one root kept every
root, session, commit and pull request of the scope out of the vault, and a
retry met the next temporary file. Transcripts a harness deletes after a set
age were lost while the scope could not be kept. Nothing was lost by the
file's going: it was never a state the root settled in, and what replaced it
is held by this call or the next. Naming the path keeps the fact that the
walk saw it, so an answer can still say the root changed under the keep. An
unreadable file is different: it exists and its bytes are being withheld,
which a person has to see. A disposal holds what is about to be deleted, so
a file moving under it means the deletion would not delete what was held;
it keeps refusing.

**Alternatives.** Retrying the call was rejected as the remedy: under a
steady run it does not converge, and `keep --all` spans every root at once.
Failing only the root whose file vanished was rejected: that root still goes
unheld for as long as its run is busy, and a run's own keep of it still
refuses. Recording the file as a loss under an automatic `--allow-loss` was
rejected: every keep of a busy root would become a `loss` record with no
receipt and a `loss` gap, though nothing was lost. Dropping the path
silently was rejected: the record would claim a listing it did not hold.
