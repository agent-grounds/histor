# DF-verifier-path: the witness verifier is pinned by absolute path

**Decision (E2E r2).** The `<program>` of `[witness] verifier` is an absolute
path. Verify hashes that file against the pin and runs that same file; it never
looks a name up in the working directory or `PATH`. A program that is not an
absolute path leaves the witness `unavailable`, as a pin mismatch does, so it
never authenticates a checkpoint and never satisfies `--require-witness`.
[§FS-witness.4](../../../requirements.md#4-verifying)

**Why.** A bare name was hashed as a file relative to the working directory but
run through a `PATH` search, so the pin could match one program while another,
unpinned one ran and authenticated the checkpoint; from any other directory the
same scope file gave `unavailable`. One absolute path names one file for both
steps, and the same question then gives the same answer wherever verify runs.
Refusing the bare name, rather than resolving it through `PATH` first, keeps the
pin independent of the caller's environment.
