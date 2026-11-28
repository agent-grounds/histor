# DF-no-backfill: old work is captured like new work

**Decision (D08).** There is no backfill mode. Old work is captured by an
ordinary `histor keep` of an enrolled target, which records `observed_at` as
now and keeps the source's own dates. A native archive is held with the
exclusive form `keep --archive TAR --run RUN-ID --digest MANIFEST-SHA`, where
`--digest` is the native evidence-manifest digest and never the tar's own
hash. [§FS-keep.6](../../../requirements.md#6-native-archives) [§FS-keep.8](../../../requirements.md#8-old-work)

**Why.** `git add` does not care how old a file is. A late capture that
records when it was made never claims continuous custody, and legacy evidence
the native verifier does not support becomes `unsupported` coverage rather
than a failed keep. Keeping the two digests apart is what lets a fixture prove
the distinction: the tar's hash passed as `--digest` fails
`native_verify_failed`.
