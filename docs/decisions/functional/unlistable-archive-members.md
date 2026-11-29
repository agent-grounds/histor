# DF-unlistable-archive-members: a tar with a sparse member is refused

**Decision.** An archive keep refuses, `native_verify_failed`, exit 1, a tar
that holds at any depth a member whose stored bytes are not the file's: a
sparse member, GNU type `S` or a pax header with `GNU.sparse.*` records, or a
multi-volume continuation, type `M`. It refuses the same way a tar with a
non-zero byte after its end-of-archive block, such as `cat a.tar b.tar`; zero
padding there is still a tar. A member of a type tar does not know is a
regular file, as POSIX has tar extract it, and is registered like one.
[§FS-keep.6](../../../requirements.md#6-native-archives) item 5 [§FS-erase.4](../../../requirements.md#4-registered-containment)

| Case | Outcome |
|---|---|
| `tar -S` of a sparse file, GNU or pax format | Refused `native_verify_failed`; nothing held. |
| A kept tar whose nested tar holds a sparse member | Refused the same way. |
| `cat a.tar b.tar`, or any non-zero byte after the end-of-archive block, at any depth | Refused `native_verify_failed`; nothing held. |
| A tar zero-padded past its end-of-archive block | Held; the padding is not a member. |
| A member of type `Z` | Registered by the SHA-256 of its bytes; erasing them takes the tar. |

**Why.** The containment row names the SHA-256 of the bytes tar extracts. A
sparse member stores only its data chunks, and in the pax 1.0 form a map
before them, so the row histor could compute from the stored bytes never
matched the file's hash: the erase took only the workspace copy, `verify` was
`ok`, and the held tar still served the secret. Expanding the holes would add
four sparse encodings and hash a size the held bytes do not bound. Rhei writes
only regular members, so no native archive is refused. An unknown type was
skipped, yet tar extracts it as a regular file, the same escape. Listing
stopped at the first zero block, yet `tar -i` reads past it into a
concatenated tar whose members were never registered, so erasing one found
nothing to erase while `show --raw` still served it; registering the parts
after the block would also have to read arbitrary trailing bytes the way
`tar -i` skips to the next header, so they are refused instead.

**Cost.** No new option, field or error code. A sparse or multi-volume tar is
not kept at all; re-create it without `--sparse` to keep it, and a
concatenated one as a single tar (`tar -A` or a fresh `tar -c`).
