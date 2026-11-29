# DF-refusal-leaves-no-objects: a call that appends no record leaves no object

**Decision.** An append stages its objects under the lock before it decides.
When it then publishes no record (the source inventory changed, a check
refused, the record could not be built or written, or a receipt was reused),
it removes every object file it created during the call before it releases
the lock. An object file that was already there, whoever wrote it, is left
alone. After a refusal the vault is byte for byte what it was, so a refused
call has nothing to report and its stdout stays empty. Only a crash, which
cannot clean up, leaves staged objects behind; verify lists them as
informational `unreferenced_object` findings. [§FS-append.1](../../../requirements.md#1-order) [§FS-cli.5](../../../requirements.md#5-the-store-is-never-silent-about-a-change)

**Why.** Every reader reaches bytes through a record: `show`, `trace` and
`restore` answer `bytes_missing` for an object no record names, and `erase`
reaches bytes only through the record that holds them. The bytes a refused
disposal staged (authored files of a worktree about to be deleted) stayed on
disk with no handle to read or erase them, while the call said it changed
nothing. Removing what the call itself created follows git's push quarantine,
where objects a refused push brought never join the repository. It adds no
verb and no collection pass, and the only state a refusal can leave is the
one the call started from.
