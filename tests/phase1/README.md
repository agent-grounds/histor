# The phase-1 acceptance proof

`tests/phase1` is the offline proof of phase 1 ([§FS-acceptance.3](../../requirements.md#3-the-offline-proof)): an
isolated runner that drives the built `histor` over synthetic fixture packs
and compares each check's transcript with a frozen golden. It is a cargo test
target with `test = false`, so a plain `cargo test` does not run it.

```text
cargo test --test phase1 -- --manifest fixtures/phase1/manifest.json
cargo test --test phase1 -- --manifest fixtures/phase1/manifest.json --only legacy_answers
cargo test --test phase1 -- --manifest fixtures/phase1/manifest.json --bless
```

## Isolation

The runner tries `unshare --user --map-current-user --net`, then
`bwrap --unshare-net`, and otherwise prints
`harness prerequisite failed: isolation unavailable` and exits 1; there is no
non-strict mode ([§FS-acceptance.4](../../requirements.md#4-isolation), [§DF-isolated-proof](../../docs/decisions/functional/isolated-proof.md#df-isolated-proof-the-acceptance-proof-runs-isolated-or-not-at-all)). It re-runs
itself inside the wrapper with a cleared environment: `TZ=UTC`, `LC_ALL=C`,
`GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, a fixed `PATH`, and
`HOME`, `XDG_*` and `TMPDIR` under the work directory `/tmp/histor-phase1`.
Under `bwrap` the real home is hidden behind an empty tmpfs. The inner process
checks for itself that only loopback is visible and the environment is the
fixed one, so starting the inner mode by hand fails the same way. Each check
gets its own homes, and originals are hidden by moving them away before a
restore. A failed run keeps the work directory, with the actual transcripts in
`actual/`. A podman wrapper is not implemented.

On Ubuntu 24.04, unprivileged user namespaces are restricted by AppArmor;
`sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` lets
`unshare` work, or install `bubblewrap`.

## The manifest and the goldens

`fixtures/phase1/manifest.json` (`histor.phase1.manifest.v1`) pins, as full
lowercase hex: every file under `fixtures/phase1` including each golden, the
histor build (the digest of `Cargo.toml`, `Cargo.lock` and `src/`), the driver
(`tests/phase1/`), the rhei commit, Git 2.43.0 by version and by a digest of
the semantics the proof relies on (object ids in both formats, merge bases,
stable patch ids, blame porcelain), and the zstd reader by its `Cargo.lock`
checksums. A placeholder, a digest that does not match, an unpinned file or a
missing one fails before any check runs.

`--bless` runs isolated, rewrites the goldens under `fixtures/phase1/expected/`
and the manifest, and the diff is the reviewable change. Any change to
`src/` or to the runner needs a bless, because the build and driver digests
move.

Histor has no test clock, so goldens are frozen by normalization
([§DF-phase1-goldens](../../docs/decisions/functional/phase1-goldens.md#df-phase1-goldens-the-first-proof-freezes-normalized-transcripts-over-hand-written-packs)): the work path becomes `$W`, capture times `<now>`, a
fixture file's hash `<fx:path>`, other 64-hex hashes `<H#n>` and 32-hex ids
`<h#n>` in order of appearance. Git oids stay raw: fixed identities and dates
make them stable. An output whose order rests on capture-time ids is logged as
a summary.

## The packs

All packs are synthetic ([§FS-acceptance.5](../../requirements.md#5-fixture-packs)).

- `legacy/`: a SHA-1 repository built by `history.sh`, with a reviewed head
  and a landed commit separated by a rebase; one rhei root without native
  evidence, two runs, three accounting-named sessions over two harnesses with
  recorded micro-USD, and a merged pull request whose body carries a rounded
  cost.
- `native/`: a SHA-256 repository, a rhei 0.7-shaped root with a prompt and a
  config in its evidence, and an archive tar whose whole-file hash differs
  from its manifest digest; `bin/rhei` is a synthetic verifier for the archive.
  The pack is hand-written: the real rhei v0.7.0 stub-agent producer slice is
  deferred, and no rhei is built or run (`native/producer.json`).
- `encoding/`: an open pull request whose head ref holds DEL.

## The checks

One check per row of the matrix in [§FS-acceptance.6](../../requirements.md#6-checks), in its order.
A matrix assertion the merged histor does not meet is logged as
`KNOWN-DEVIATION` and frozen, and does not fail the check.

| Check | Covered | Not covered, and why |
|---|---|---|
| `ingest_idempotency` | keep twice, a new review, changed bytes | |
| `legacy_answers` | line, commit, pull-request and issue queries with originals hidden; strict exits; absent work; missing file at `HEAD` | review rows, model rows and the patch-id candidate: no adapter emits them (known deviations). The commit and pull-request answers are complete, not partial: a root without native evidence grades `rhei-prompts` `not_applicable` (known deviation) |
| `native_custody_recovery` | restore from the vault alone, prompts and configs byte-equal, hash-named exports, inventory, native findings, diff A against C, missing base, `--allow-partial`, custodian base | the archive is checked through `show --raw`: `keep --archive` takes no `--work`, so no restore by work reaches it (known deviation) |
| `answer_equality` | raw trace bytes across reindex, relocation, HOME/TZ/locale, alias and policy edits, for complete, partial and erased stores; DEL | tie rules: no fixture yet |
| `binding_launches_hooks` | bind, child exit, reused root, commit-msg trailer, multi-ref and deletion pre-push for SHA-1 and SHA-256 | second-tree work, joins, cleared launch, raw residue, two detached starts, false terminal receipt, covered backport: these need the fleet's launch scripts, outside this repository |
| `rewrites` | every listed case | |
| `topologies` | self-contained and thin bundles, missing base, zero distance, orphan, merge parents, forge squash | all merge bases with ties, stack, retarget, release-only, queue, squash without forge, multi-work squash, abandoned work: not yet written |
| `disposal` | two roots plus the workspace, unowned refusal, durable loss | the retirement gap (phase 2), a changed boundary, a full disk, continuous writer exclusion: need injection points histor does not have |
| `crash_integrity_index` | corrupt objects, records, parents and `HEAD`; a crash before and after `HEAD`, simulated by a stray record; index states | fault injection at every fsync and rename: histor has no injection point |
| `erasure_witness_scope` | intent, pending, completed and dry-run erasure, no resurrection, raw show, abbreviated and malformed selectors, witness off and `--require-witness`, ownership conflict, hidden scopes | witness states beyond off, prefix collisions: not yet written |
| `archive_digest` | every listed case | |

Not implemented anywhere: the fresh-producer check (it needs the deferred
producer), and the private-manifest run of a real legacy export, which by
design never enters this repository.
