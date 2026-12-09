# DF-unrecorded-session-resolves-to-its-work: a session resolves to the scope naming it, and only then to the scope recording its work

**Decision.** A `keep` of a `session:` target resolves its scope in two
steps. First, as before any session was kept for its work, to the scope
whose roots' accounting names the session, whether or not the call names
`--work`; an explicit `--scope` that does not name it while another scope's
accounting does is refused `scope_forbidden`. Only when no authorized
scope's accounting names the session, and the call names `--work W`, does it
resolve to a scope that could keep it as an unrecorded session of W
([§DF-unrecorded-session-is-kept-for-its-work](unrecorded-session-is-kept-for-its-work.md#df-unrecorded-session-is-kept-for-its-work-a-session-no-accounting-names-is-kept-when-a-keep-names-its-work-and-answers-for-it-as-unrecorded)) and whose vault records W. When some scope
could keep it and none records W, the keep is refused `work_unrecorded`,
exit 2: such a session's only tie to a scope is W, so unlike a keep of any
other target, whose owner records W on first use
([§DF-keep-work-is-recorded](keep-work-is-recorded.md#df-keep-work-is-recorded-keep---work-records-the-work-it-names-on-first-use-as-before)), it never records W itself. [§FS-keep.2](../../../requirements.md#2-targets) item 2
[§FS-scope-file.5](../../../requirements.md#5-ownership) item 2

**Why.** Every scope that enrolls sessions and gives the usual harness
locators could keep any session as unrecorded, so letting that ability
count as ownership made every such scope an owner of every session the
moment `--work` was given. A machine with one scope per project then
refused `identity_conflict` for each keep without `--scope`, including a
session one project's accounting names, which resolved to that project
before; and the unrecorded keep itself could only be used with `--scope`,
which the wiring never passes. Worse, an explicit `--scope` held a session
another scope's accounting names as its own unrecorded session, an
explicit scope overriding a known owner, which ownership forbids. The
scope whose accounting names a session is its owner; for a session none
names, the work the keep names is the only record of where it belongs, and
the scope that records that work is the one a keep could append it to at
all.

**Alternatives.** Requiring `--scope` for every unrecorded keep was
rejected: the wiring does not know the scope, and a session named in
accounting would still have resolved ambiguously. Choosing the unrecorded
owner by the scope's plan roots or checkouts was rejected: an unrecorded
session ran outside any root, and its transcript says nothing of the
checkout a record could trust.
