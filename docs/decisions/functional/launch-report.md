# DF-launch-report: a launch reports its custody in its report, not on stdout

**Decision.** Once `begin` has launched its command, stdout belongs to the
child: begin writes nothing to it, before or after the child exits, although
it appended a `bind` record and, with `--keep-on-exit`, a capture. That is one
of two exceptions to a changed store always reporting on stdout; the other is
the replica's protocol channel, `replica receive` and `replica send --stdio`
([§FS-replica.4](../../../requirements.md#4-protocol)). The report
written to `--report` carries what begin appended instead: the bind `record`,
and beside `capture_status` the capture's `capture_record` and `receipt`,
each exactly as keep's `histor.result.v1` gives them, or `null` when no
capture was requested or it appended and matched nothing.
[§FS-cli.5](../../../requirements.md#5-the-store-is-never-silent-about-a-change) [§FS-begin.4](../../../requirements.md#4-exec) [§FS-begin.5](../../../requirements.md#5-keep-on-exit-and-the-report)

**Why.** Begin already hands its exit code to the child; a result line after
the child's output would corrupt a stream a driver parses, and a wrapper
cannot tell where the child's bytes end. The report is the channel a driver
asked for, so it is where the change is reported, and it must name the
custody it obtained: `capture_status: held` without the record that holds it
gives the driver nothing to cite to `show`, `trace` or `restore`. Reusing
keep's `record` and `receipt` rules adds no new meaning, only two fields. A
command that cannot be spawned never gave stdout away, so it still prints what
bind only prints ([§FS-begin.6](../../../requirements.md#6-exit-codes) item 2).
