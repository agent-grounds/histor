# DF-unlistable-archive-members: a tar with a sparse member is refused

**Decision.** An archive keep refuses, `native_verify_failed`, exit 1, a tar
that holds at any depth a member whose stored bytes are not the file's: a
sparse member, GNU type `S` or a pax header with `GNU.sparse.*` records, or a
multi-volume continuation, type `M`. A member of a type tar does not know is a
regular file, as POSIX has tar extract it, and is registered like one.
[§FS-keep.6](../../../requirements.md#6-native-archives) item 5 [§FS-erase.4](../../../requirements.md#4-registered-containment)

| Case | Outcome |
|---|---|
| `tar -S` of a sparse file, GNU or pax format | Refused `native_verify_failed`; nothing held. |
| A kept tar whose nested tar holds a sparse member | Refused the same way. |
| A member of type `Z` | Registered by the SHA-256 of its bytes; erasing them takes the tar. |

**Why.** The containment row names the SHA-256 of the bytes tar extracts. A
sparse member stores only its data chunks, and in the pax 1.0 form a map
before them, so the row histor could compute from the stored bytes never
matched the file's hash: the erase took only the workspace copy, `verify` was
`ok`, and the held tar still served the secret. Expanding the holes would add
four sparse encodings and hash a size the held bytes do not bound. Rhei writes
only regular members, so no native archive is refused. An unknown type was
skipped, yet tar extracts it as a regular file, the same escape.

**Cost.** No new option, field or error code. A sparse or multi-volume tar is
not kept at all; re-create it without `--sparse` to keep it.
