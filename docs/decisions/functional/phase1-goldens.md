# DF-phase1-goldens: the first proof freezes normalized transcripts over hand-written packs

**Decision (T5).** Until histor carries the internal test clock and RNG, the
phase-1 runner freezes its goldens by normalization: it runs in one fixed work
directory, fixes fixture and Git dates, and rewrites the work path, capture
times and capture-dependent hashes to stable labels before it compares a
transcript. Outputs whose order rests on a capture-time id are logged as a
summary. The native pack is hand-written in rhei 0.7's shape, not produced by
a pinned rhei run; the manifest pins the rhei commit and marks the producer
deferred. A matrix assertion the merged histor does not meet is logged as a
known deviation and frozen, so a change in either direction shows in review.
[§FS-acceptance.4](../../../requirements.md#4-isolation) [§FS-acceptance.5](../../../requirements.md#5-fixture-packs)

**Why.** Histor has no production clock override and must not gain one, so
the proof cannot make capture times equal; it can only refuse to compare
them. A labelled hash still proves equality where it matters, because the
same bytes get the same label within a transcript. Building rhei inside the
proof would make the smallest proof depend on a second toolchain and a
network fetch the isolation forbids; a synthetic pack exercises the same
reader. Freezing a known deviation keeps the proof green on what histor does
today without pretending the assertion holds.
