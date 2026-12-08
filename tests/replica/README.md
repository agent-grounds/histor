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
    --only bound --max-record-bytes 65536 --max-object-bytes 4194304 --session-bytes 16777216 \
    --report bound.json
cargo clippy --features replica-proof --test replica -- -D warnings
```

`--only tests|crash|kills|bound` (repeatable) runs some sections, `--kills N`
and `--seed N` replace the manifest's draw, `--span MS` replaces the span the
kills' delays are drawn within, which the run prints, `--jobs N` bounds the
threads, and `--report FILE` copies the report out. `--work DIR` names the
work directory itself, which must not exist: the runner makes it, mode 0700,
and removes it after a pass. The default is a fresh
`$TMPDIR/histor-replica-<pid>-<n>`, made the same way, so the runner never
empties or reuses a directory it did not make.

## The measured bound, unisolated

A home whose container allows no namespace measures the bound inside its own
limits with the same runner, alone and unisolated
[§FS-acceptance.7](../../requirements.md#7-the-replicas-proof) item 7:

```text
cargo test --locked --release --no-run --features replica-proof --test replica \
    --target-dir target/replica-proof
#   Executable tests/replica/main.rs (target/replica-proof/release/deps/replica-<hash>)
# copy that file and target/replica-proof/release/histor into the container, then:
./replica-<hash> --unisolated-bound --max-record-bytes 1048576 \
    --max-object-bytes 268435456 --session-bytes 536870912 --histor ./histor > bound.json
```

The three limits are required; `--seed N` replaces the noise's seed and `--work
DIR` names the scratch directory, which must not exist. No manifest is read
and no other section runs. Before it makes anything the run refuses, exit 1,
root or any effective capability, a umask that masks a bit of 0750, which
the receive refuses, a missing `git`, `/bin/sh`, `/bin/cat`,
`/usr/bin/sha256sum` or `/usr/bin/cut`, and a histor without the
`admit.after_head` failpoint it pauses at. It then sets the isolated run's
fixed environment, makes the scratch directory, mode 0700, points `TMPDIR`,
`HOME` and the XDG directories into it, writes its verifier scripts there
rather than to the build's temporary directory, measures the bound as the
`bound` section does, removes the directory, pass or fail, and prints the
report, `isolated` false, alone on stdout; its progress goes to stderr. A run
killed from outside leaves the directory behind. The histor it runs is a
`failpoints` build and is never installed; its own target directory keeps it
from replacing a release build's `histor`. Both binaries link the C library
dynamically, so they are built where it is no newer than the container's,
such as in a container of the same release.

## Isolation

The runner reuses phase 1's isolation as it is (`#[path]` to
`tests/phase1/isolate.rs`), and phase 1's runner and goldens are not touched:
`unshare`, else `bwrap`, else exit 1 with
`harness prerequisite failed: isolation unavailable`, with no unisolated mode
[§FS-acceptance.4](../../requirements.md#4-isolation). The inner
process checks its isolation for itself, then refuses, exit 1 with
`harness prerequisite failed: git is not on PATH`, before anything runs
where no `git` answers on the isolation's fixed `PATH`: a replica
integration test returns early without one, as it may anywhere, and would
count as passed. The `tests` section proves that refusal on a `PATH` of one
empty directory [§FS-acceptance.7](../../requirements.md#7-the-replicas-proof) item 6. `CARGO_TARGET_TMPDIR` is bound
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

- `bound`: the `max_record_bytes`, `max_object_bytes` and `session_bytes`
  the bound is measured at unless the command line chooses others. The
  record and object limits are the enrollment the spec gives as its
  example, 1 MiB and 256 MiB; the session is 64 MiB, so the run's own
  measure of a unit that reaches it stays cheap, and a home measures the
  `session_bytes` it enrolls unisolated.
- `kills`: the count and seed of the random kills.
- `failpoints`: every point the build declares, each with `crash`, the
  runner's own crash there, or the integration test that crashes there.
- `cases`: each case of [§FS-acceptance.7](../../requirements.md#7-the-replicas-proof) item 4, in that item's own words,
  each bullet on one line without its closing `;` or `.`, with what proves
  it: an integration test, `crash:<point>`, `kills`, `bound`, or
  `default:<file>::<test>`, a test a default build runs for a refusal only a
  default build makes.

A case of item 4 the manifest leaves out, or one it names that item 4 does
not, a failpoint the source declares and the manifest does not name, one the
build does not carry, a case with no proof, or a proof that does not resolve
fails the run before anything runs.

## The sections

- `tests`: every replica integration test, inside the isolation.
- `crash`: each point a pipe pair reaches is armed to pause, which proves it
  was reached, and the process stopped there, the receive for a point on
  home's side, else the run, is killed with SIGKILL. A run that ends before
  its point fails at once. The two points no pipe pair reaches, a restore's
  publication and the sender's acceptance of an epoch, are crashed by the
  integration tests the manifest names, which check what item 3 asks that
  applies there.
- `kills`: a send of several units, the sender, its receive or both killed
  after a delay drawn from the seed, within an unkilled send's time. A draw
  whose kill finds nothing alive to stop is drawn again, below the time that
  send took. A receive is stopped with SIGSTOP and killed only once `/proc`
  shows it stopped, so one that ends on its own as the signal comes counts
  as nothing found alive; the section first proves that on a child that has
  ended and one that has not. Beside the draws, the one kill a draw meets only in a window of
  milliseconds, the receive's inside the derived files of the last unit
  after its `HEAD`, is made directly: `index/head` withdrawn and its line
  left staged in the vault's `tmp/`.
- `bound`, last and alone: a unit whose one record nears `max_record_bytes`
  and one whose object nears `max_object_bytes`, then, at a home enrolled at
  `session_bytes`, one unit of captures whose records together reach it,
  which a scripted peer sends because histor's sender sends minimal units:
  home holds a unit's records in memory until its commit. Each is paused at
  its `HEAD`. The report, `isolated` true, records the wall time to there
  and the peak resident memory of both sides, the scripted peer's null; a
  histor's peak it cannot read, `/proc` closed or the receive not the
  send's child, fails the bound.

After every crash and kill [§FS-acceptance.7](../../requirements.md#7-the-replicas-proof) item 3: `verify`, run as an audit
runs it with the scope's `[replica]` table and its control, has only
informational findings, or `head_missing` alone in an epoch's vault the
crash left with no `HEAD`, and `scope_unknown` where it left no vault;
`HEAD` is the old head or the last record of a unit the session sends, as
the sender cuts units from the origin's chain; no file is left but those
[§FS-replica.14](../../requirements.md#14-refusals-and-error-codes) item 5 allows; the sender's state parses with no sticky code
and no fault; and a retry admits, leaves home level with the origin, and
leaves no staged file after a unit, no session directory and no temporary
file at the sender. A retry to a home already at the origin's head admits
nothing and takes no lock, so the stale or missing index and the files
staged for it in `tmp/` stay; after a kill the next lock, a `reindex`,
reclaims them, and home is level with none of them left.
