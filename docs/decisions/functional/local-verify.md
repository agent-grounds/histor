# DF-local-verify: verify is local, and a changed store always reports

**Decision (D06).**

1. Verify reads only local files. It takes a witness checkpoint with
   `--witness-file` and never fetches; fetching is the caller's step.
   [§FS-verify.1](../../../requirements.md#1-local-only) [§FS-witness.4](../../../requirements.md#4-verifying)
2. Whenever a call changed the store, stdout carries the `histor.result.v1`
   result, receipt included, even when a later step such as witness
   publication failed; stderr then carries `histor.error.v1` and the exit is 1.
   When nothing changed, stdout is empty on error. [§FS-cli.5](../../../requirements.md#5-the-store-is-never-silent-about-a-change)
3. A `HEAD` renamed into place whose fsync failed is a changed store too: the
   result names the record with a null receipt beside the error, exit 1, and
   the retry fsyncs `HEAD` before it returns the receipt. The record is not
   hidden, because `HEAD` already names it, and custody is not claimed,
   because it is not yet durable. [§FS-append.2](../../../requirements.md#2-crashes)
4. `index_missing` and `index_stale` are informational; `index_inconsistent`
   always fails; `record_invalid` covers shape and cardinality. [§FS-verify.3](../../../requirements.md#3-findings)
5. A witness checkpoint for another scope is `foreign` and fails with
   `witness_foreign`, never `conflict`; a present file whose last line is not
   one canonical checkpoint is `malformed`, which, like `unavailable`, is no
   evidence and fails only `--require-witness`. [§FS-witness.4](../../../requirements.md#4-verifying)
6. (D71) A missing derived file reads the same whichever derived directory
   held it: an absent `index/head` or expected `refs/work` entry is
   `index_missing`, informational, since reindex rebuilds it from records
   alone; a present but wrong one is `index_inconsistent`, because something
   wrote bytes the history does not support. [§FS-verify.3](../../../requirements.md#3-findings)
7. The verify witness is `{state, seq, head, authenticated}`: `authenticated`
   is `true` only when the pinned verifier accepted the checkpoint, so an
   `equal` that `--require-witness` refuses reads differently from one it
   accepts. A rejection's finding says the verifier rejected the checkpoint,
   not that it disagrees with the chain; a verifier that could not be started
   rejected nothing and leaves an `equal` or `behind` state `unavailable`,
   while a `conflict` still fails
   ([§DF-verifier-not-run](verifier-not-run.md#df-verifier-not-run-a-verifier-that-cannot-be-started-leaves-the-witness-unavailable)). [§FS-output.4](../../../requirements.md#4-historverifyv1) [§FS-witness.4](../../../requirements.md#4-verifying)

**Why.** A verify answer is then a pure function of local bytes, so the same
vault always verifies the same way. And a receipt is never lost to a failure
that happened after custody was already durable. A witness state names what
is wrong, a fork, the wrong file or no evidence, without letting a replaced
vault pass.
