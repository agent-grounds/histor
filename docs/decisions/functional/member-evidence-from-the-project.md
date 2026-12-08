# DF-member-evidence-from-the-project: a Panta member holds its own records from its project's runtime

**Decision.** A rhei root that is a directory member of a Panta project, a
directory holding `index.rhei.md` whose parent holds `index.panta.md`, also
holds, from the project's `runtime/`, the records of its own tasks: the start
records under `runtime/evidence/runs/<run-id>/`, the objects they name as
stored copies under `runtime/evidence/objects/sha256/`, and the spawn records
under `runtime/spawns/`. Each is held under the tree prefix `.panta/` at its
path in the project. A record is the root's when its `task_id` (a spawn
record's `task`) is a task of the root: its id up to the first `.` is the
root directory's name. `rhei-prompts` grades the start records at either
place, and the uncovered-agent-task check reads spawn records at either
place. The root's id, its selector and its own files are unchanged; its own
top-level `.panta`, when its walk lists one, is omitted with reason
`reserved`. The project's records are taken as the root's own files are:
through no symbolic link, and a record whose path a root would omit, a
secrets file's name among them, is omitted at its `.panta/` path with that
reason.
[§FS-workspace.1](../../../requirements.md#1-what-a-rhei-root-keeps)
[§FS-sources.5](../../../requirements.md#5-prompts) item 3
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)
[§FS-keep.9](../../../requirements.md#9-the-capture-record) item 3

**Why.** `rhei run <project> --rhei <member>` writes a member's accounting,
results and program logs into the member, and its start records, the prompt
and config objects they name and its agent spawn records into the project,
which is no root: it holds `index.panta.md` and no `*.rhei.md`. A keep of the
member therefore held no recorded prompt, so every plan laid as a member
answered `rhei-prompts` `gap missing_evidence` and no pull request it made
could trace `complete`, and an agent task with no invocation record never
showed, because the spawn record that names it was never held. Reading the
project's records into the member's own capture fixes the plans already laid
as well as new ones, which a change of rhei's layout could not, and keeps one
root, one id and one work per member. It holds what rhei recorded and no
more: an invocation of an earlier run whose start record rhei never wrote
stays a `rhei-prompts` gap
([§DF-every-invocation-has-its-start-record](every-invocation-has-its-start-record.md#df-every-invocation-has-its-start-record-rhei-prompts-is-graded-per-agent-invocation)).

Choosing records by task rather than by the invocation ids the root's
accounting names keeps a start record whose invocation record was never
written, as one a crash cut short, and the program and callback records of the
root's tasks; every start record of the root's own invocations is among them,
since each invocation is of one of its tasks. rhei qualifies a member's tasks
as `<member-id>.<local-id>` and refuses a member id holding a `.`, so the
prefix names exactly one member. The prefix keeps the project's paths apart
from the root's own: rhei's discovery skips dot names, so no member is called
`.panta`, and a root that holds such an entry anyway loses it to a named
omission rather than to a duplicate tree path that would refuse the call.
The project is not the root, so nothing guards it but these rules: a link
at `runtime` written by anything that can write the checkout would otherwise
bring another project's or another scope's prompts into this scope's vault
and read them as this member's evidence.

**Alternatives.** Treating the project directory as the root was rejected: a
project holds many unrelated members, and they would merge into one work.
Having rhei write evidence into the member was rejected here: it needs a rhei
release and leaves the history already written where it is. Holding every
record of the project in each member was rejected: it would put another
member's prompts into a work that never ran them.
