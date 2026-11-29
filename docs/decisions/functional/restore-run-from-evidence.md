# DF-restore-run-from-evidence: a restored file names only the run its evidence ties it to

**Decision.** A manifest file row's `run` is the run the evidence ties that
file to, read from the record that holds it: the `run` its capture item
records, as `keep --archive --run` does, else the run node its item's target
is `part-of` in that record's relations, as a session its accounting names
under a run is. Every other row's `run` is null: a root's own files, a
workspace observation, a disposal's uncommitted files and a commit's bundle.
[§FS-restore.2](../../../requirements.md#2-layout) item 5

**Why.** A record's relations name every run its root establishes, so the
first of them, given to every row, credited a disposal's hand edits and the
bundles of commits made outside any run to a run, while an archive kept with
`--run` named none. A root spans all of its runs and a workspace is no run's,
so a row names a run only where a held fact joins that file's own item to it
([§FS-sources.2](../../../requirements.md#2-joining)): the same question gives
the same bytes, and no new field or inference is added.
