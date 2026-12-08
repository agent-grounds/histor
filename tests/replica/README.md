# The replica's isolated proof

`tests/replica` is the proof of the replica [§FS-acceptance.7](../../requirements.md#7-the-replicas-proof): a sender and a
receiver, two `histor` processes over a pipe pair, run inside the acceptance
isolation through every case of item 4, a crash at every failpoint, random
kills, and the measured admission bound. It is a cargo test target with
`test = false` that requires the `replica-proof` feature, so neither a plain
`cargo test` nor `--all-targets` builds it.

```text
cargo test --features replica-proof --test replica -- --manifest fixtures/replica/manifest.json
cargo test --features replica-proof --test replica -- --manifest fixtures/replica/manifest.json --only crash
cargo test --features replica-proof --test replica -- --manifest fixtures/replica/manifest.json \
    --only bound --max-record-bytes 65536 --max-object-bytes 4194304 --report bound.json
cargo clippy --features replica-proof --test replica -- -D warnings
```

`--only tests|crash|kills|bound` (repeatable) runs some sections, `--kills N`
and `--seed N` replace the manifest's draw, `--jobs N` bounds the threads,
`--work DIR` places the work directory (default
`$TMPDIR/histor-replica-<pid>`), and `--report FILE` copies the report out.

## Isolation

The runner reuses phase 1's isolation as it is (`#[path]` to
`tests/phase1/isolate.rs`), and phase 1's runner and goldens are not touched:
`unshare`, else `bwrap`, else exit 1 with
`harness prerequisite failed: isolation unavailable`, with no unisolated mode
[§FS-acceptance.4](../../requirements.md#4-isolation). The inner
process checks its isolation for itself. `CARGO_TARGET_TMPDIR` is bound
writable, since the tests write their verifier scripts there. A failed run
keeps the work directory.

## The replica's integration tests, run inside

`replica-proof` sets `failpoints` and compiles each test of
`tests/integration/replica_*.rs` as a plain `pub fn`
(`#[cfg_attr(not(feature = "replica-proof"), test)]`); this target includes
those modules by `#[path]` and calls each from `table.rs` on a pool of
threads, catching each panic as that test's failure. Every test the sources
declare must be in the table, and the other way round, before anything runs.
`tests/integration` refuses to build with `replica-proof`, where none of
those tests would run.

## The manifest

`fixtures/replica/manifest.json` (`histor.replica.manifest.v1`) states:

- `bound`: the `max_record_bytes` and `max_object_bytes` the bound is
  measured at unless the command line chooses others. The defaults are the
  enrollment the spec gives as its example, 1 MiB and 256 MiB.
- `kills`: the count and seed of the random kills.
- `failpoints`: every point the build declares, each with `crash`, the
  runner's own crash there, or the integration test that crashes there.
- `cases`: each case of [§FS-acceptance.7](../../requirements.md#7-the-replicas-proof) item 4 with what proves it: an
  integration test, `crash:<point>`, `kills`, `bound`, or
  `default:<file>::<test>`, a test a default build runs for a refusal only a
  default build makes.

A failpoint the source declares and the manifest does not name, one the
build does not carry, a case with no proof, or a proof that does not resolve
fails the run before anything runs.

## The sections

- `tests`: every replica integration test, inside the isolation.
- `crash`: each point a pipe pair reaches is armed to pause, which proves it
  was reached, and the process stopped there, the receive for a point on
  home's side, else the run, is killed with SIGKILL. The two points no pipe
  pair reaches, a restore's publication and the sender's acceptance of an
  epoch, are crashed by the integration tests the manifest names.
- `kills`: a send of several units, the sender, its receive or both killed
  after a delay drawn from the seed, within an unkilled send's time.
- `bound`, last and alone: a unit whose one record nears `max_record_bytes`
  and one whose object nears `max_object_bytes`, each paused at its `HEAD`.
  The report records the wall time to there and both sides' peak resident
  memory.

After every crash and kill [§FS-acceptance.7](../../requirements.md#7-the-replicas-proof) item 3: `verify`, run as an audit
runs it with the scope's `[replica]` table and its control, has only
informational findings; `HEAD` is the old or a later unit head; no file is
left but those [§FS-replica.14](../../requirements.md#14-refusals-and-error-codes) item 5 allows; the sender's state parses with
no sticky code and no fault; and a retry admits and leaves home level with
the origin.
