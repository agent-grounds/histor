# DF-runs-from-run-reports: a run named only by its run report is still a run

**Decision.** A keep of a rhei root also relates `part-of` the root every run
a held history report names: rhei writes `runtime/run-reports/<timestamp>-<run-id>.md`
at the end of each run, and the stem of that file name after its last `-` is
the run id. An empty id names nothing. Such a run's evidence is its first run
report by path, used only when no invocation record and no
`runtime/run.json` names it, so a run those records name keeps its existing
evidence and its `tasks`; a run only a report names has no tasks.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)

**Why.** `runtime/run.json` names only the latest run, and invocation records
exist only for runs that spent an agent, so an earlier run often survives in
its history report alone. Without the report, a query for that run answered
`no_record` with "no retained record is reached", although the held root
carries the report that names it: a held answer reported as nothing held. The
report's file name is rhei's own retained producer key, the same one rhei
reads to reserve run identities, so the join stays by key
([§FS-sources.2](../../../requirements.md#2-joining)) and follows from held bytes. Reading the
name rather than the report's `Run:` header keeps one rule for every report
rhei writes, including a report whose body histor cannot parse.
