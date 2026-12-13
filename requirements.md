# Requirements

Declare each behavior or requirement inline as an H2: `## FS-slug: …`.

Histor's phase 1 is specified below. The points run from the model and its
identifiers, through the command line verb by verb, to the storage format, the
custody rules, the sources, privacy and the acceptance proof. Every example
here is synthetic: no id, path or figure in this file comes from a real
session. [§GRUND-histor.2](docs/grund.md#2-what-histor-does-about-it)

## FS-model: the record of finished work, in five nouns

Histor keeps the record of finished work and answers one question: **what
happened behind this?** "This" is a line of code, a commit, a pull request, an
issue, a matter, a sent message or a work. The answer walks back through the
changes, pull requests, rhei runs, reviews, agent sessions, models and exact
prompts, and names every gap.

### 1. Four ideas

1. **Content-addressed custody.** Every kept byte is an object named by its
   SHA-256. Every act of keeping is an immutable record in one append-only chain
   per scope. A home may keep frozen recovery epochs of a scope beside its live
   one. Each epoch is its own vault with one linear chain. Nothing appends to a
   frozen epoch, and a reader names an epoch. [§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) [§DF-replica-epochs](docs/decisions/functional/replica-epochs.md#df-replica-epochs-recovery-opens-a-new-epoch-and-erasures-carry-forward)
   [§FS-objects](requirements.md#fs-objects-exact-bytes-and-the-trees-that-list-them) [§FS-records](requirements.md#fs-records-the-immutable-chain)
2. **One opaque work id joins everything.** A work id is `histor:v1:<32hex>`.
   It travels as a commit trailer, a pull-request description block and an
   environment variable, and reveals nothing about the work. [§FS-begin](requirements.md#fs-begin-bind-a-work-to-a-launch)
3. **Answers are graded, never guessed.** Every relation carries a basis and
   its evidence. Proximity and patch-id matches are only candidates. Missing
   data is a named gap, and absence is never explained without evidence.
   [§FS-coverage](requirements.md#fs-coverage-graded-answers-and-named-gaps)
4. **Histor guards deletions, not moves.** The last copy of required bytes is
   destroyed only after histor issues a crash-durable receipt, or after a
   person records the loss. [§FS-workspace](requirements.md#fs-workspace-a-workspace-is-deleted-only-after-its-custody) [§DF-retirement-in-phase-2](docs/decisions/functional/retirement-in-phase-2.md#df-retirement-in-phase-2-retirement-archive-intake-waits-for-phase-2)

### 2. Five nouns

| Noun | Meaning | Identity |
|---|---|---|
| scope | One owner's isolated vault, enrollment boundary and append chain; at a home, frozen recovery epoch vaults may sit beside its one selected live epoch ([§FS-model.1](requirements.md#1-four-ideas) item 1). | An opaque 32-hex `scope_id`, plus a local alias, its `name`. |
| work | One undertaking across runs, launches, sessions, models, commits, pull requests and messages. | `histor:v1:<32hex>`: 128 random bits, with no time or scope bits. |
| object | Exact original bytes, stored as one dictionary-free zstd frame. Trees, policies and event bodies are structured objects; archives, logs and bundles stay opaque bytes. | `object:<sha256 of the uncompressed bytes>` |
| record | Immutable canonical JSON in the scope's chain. | `record:<sha256 of the record file>` |
| relation | A typed, directed assertion `(from, type, to, basis, evidence)` inside an erasable event body. | The SHA-256 of the canonical assertion, without its observation time. |

### 3. Receipts

A receipt is not a sixth noun. It is the id `record:<64hex>` of a record that
confers custody, or `null` when no record does. A receipt can be shown with
`histor show` like any record id. [§DF-receipt-is-a-record](docs/decisions/functional/receipt-is-a-record.md#df-receipt-is-a-record-a-receipt-is-a-typed-record-id)

### 4. Relations

1. Relation types are exactly `part-of`, `authored`, `lands`, `rewrites`,
   `reviews`, `supersedes` and `answers`, whatever the basis. `(A, type, B)`
   reads "A type B": a run is `part-of` a root, a session `authored` a commit,
   a commit `lands` a work or pull request, a work `rewrites` a remote head
   it pushed over, C `supersedes` B, a review `reviews` a revision, a pull
   request `answers` an issue.
2. Contradictory assertions coexist; identical assertions deduplicate by id.
3. A relation lives in an erasable event body, never in a record header.

### 5. The git correspondence

Histor follows git wherever git has an answer.

| git | histor |
|---|---|
| blob | object: the SHA-256 of the raw bytes, without git's type or length header |
| tree | tree object `{schema, entries}`, listing what is held; omissions live in the event body |
| commit | record, with `parent`, `seq`, `kind`, `work`, `policy`, `tree`, `body`, `objects` and `erasure` |
| `.git/HEAD` | `HEAD`, holding `record:<64hex>`; authoritative |
| `refs/` | `refs/work/<32hex>`; derived and rebuildable |
| packfile | none: objects are loose zstd files, and native archives stay whole |
| `git fsck` | `histor verify`, read-only |
| `git log`, `git show` | `histor log`, `histor show` |
| `git blame` | `histor trace line:…` |
| reflog expiry | erasure with a tombstone; hashes never change |
| bundles | revision custody, using git's own bundle bytes, trailers and hook protocols |

## FS-refusals: what histor leaves to the tools that know

Each duty stays with the tool that knows the fact first-hand.

### 1. Who owns what

| Tool | Owns |
|---|---|
| rhei | Runs, tasks, reviews, accounting, prompts, native evidence and archives. |
| ephor | Matters and the retirement record. |
| akoe | Send records. |
| praktor | Reading harness log formats. |
| skopos | Analysis. |
| grund | The why. |
| histor | Custody and resolution. |

### 2. Five refusals

Each refusal is checkable in histor's code.

1. Histor writes into no repository or workspace. It reads sources, and writes
   only its vault, its scope files, a `--report` file and a restore
   destination, and for a replica the receiver's ledger and incoming buffers
   and the sender's protected state ([§FS-replica](requirements.md#fs-replica-custody-copies-at-an-enrolled-home)).
2. Histor defines no second evidence model: it keeps the producers' evidence
   as bytes and refers to it.
3. Histor owns no execution or admission policy, though a disposal gate may
   read its receipts. Replica admission ([§FS-replica.6](requirements.md#6-admission)) is a storage-integrity
   rule about which records a vault accepts, not a policy for work.
4. Histor writes no transcript parser of its own. [§FS-sources.4](requirements.md#4-decoding-is-not-histors)
5. Histor maintains or checks no spec graph, and keeps no read statistics.

## FS-identifiers: selectors name every entity exactly once

### 1. Grammar

```text
histor:v1:<32 lowercase hex>                work
record:<64 hex>        object:<64 hex>      store ids
git:sha1:<40 hex>      git:sha256:<64 hex>  revisions (git:<hex> uses the repository's format)
pr:<host>/<owner>/<repo>#<n>                pull request
issue:<host>/<owner>/<repo>#<n>             issue
rhei:<origin>/<root-id>                     rhei root
session:<origin>/<harness>/<native-id>      agent session
matter:<origin>/<native-id>                 ephor matter
mail:<account>/<encoded-message-id>         sent message
line:<repo-relative-path>:<start>[-<end>]   lines (path:start[-end] is shorthand)
workspace:<encoded-absolute-path>           a disposal's uncommitted files
```

A run, a review, an agent invocation and an agent spawn are named under
their root: `rhei:<origin>/<root-id>/run/<run-id>`,
`rhei:<origin>/<root-id>/review/<task-id>/<attempt>`,
`rhei:<origin>/<root-id>/invocation/<record>`, where `<record>` is the file
name of the invocation's accounting record without `.json`
([§FS-sources.3](requirements.md#3-sessions-in-phase-1)), and
`rhei:<origin>/<root-id>/spawn/<record>`, where `<record>` is the file name
of the agent spawn record without `.json` ([§FS-sources.5](requirements.md#5-prompts) item 3). A review identity, as
`keep --review` takes it, is `<origin>/<root-id>/<task-id>/<attempt>`.

A `workspace:` selector is the target a disposal prints
([§FS-keep.9](requirements.md#9-the-capture-record) item 4): the canonical boundary path, absolute, as one
percent-encoded component. A workspace is no node: the selector resolves to
that workspace's captures, every record whose items name it, so trace and
restore answer from them and what they name, link refuses it as it
refuses a record or an object, and show refuses it as it refuses a line
([§FS-show](requirements.md#fs-show-one-record-object-or-entity) item 4).
[§DF-workspace-selector](docs/decisions/functional/workspace-selector.md#df-workspace-selector-a-disposals-workspace-target-is-a-selector)

### 2. Parsing

1. Reserved delimiters (`/`, `#`, `:`, `%`) inside a component, and control
   bytes, are percent-encoded with uppercase hex and decoded exactly once.
   Invalid encoding refuses with exit 2.
2. A line path is relative: never absolute, never traversing, and with no empty,
   `.` or `..` component. A range is positive, ordered (`start <= end`) and
   inside the file at the resolved revision. A path component never holds `/`,
   so an encoded `%2F` separates components as a bare `/` does, and the rule
   holds for the decoded path; the query id spells the path with bare `/`.
3. A malformed selector's refusal names the form it came closest to, so a
   retry is one edit away. Text with no `:` that is all hex digits, at least
   4 of them (git's shortest abbreviation), is refused as a git id: shorter
   than 12 digits, not lowercase, or longer than 64. Text with no `:` that
   names a revision the way git does, and not by its id, is refused as a
   revision, `a revision is git:<12-64 lowercase hex>, not "main"`: `HEAD`,
   `@`, or text holding `~`, `^` or `@{`, which no ref name holds; and, under
   `trace --repo`, text that checkout resolves as a revision. Any other text
   with no `:` is refused with its lines, `line:<text>:<start>[-<end>]`; the
   current directory never decides which ([§FS-trace.10](requirements.md#10-resolving-the-query) item 1). Text whose
   part before the first `:` is a lowercase word that names no selector type,
   and that is no line shorthand either, is refused as that unknown type,
   listing the types. Each detail is in `detail`; `candidates` stays empty.
   [§DF-selector-hints](docs/decisions/functional/selector-hints.md#df-selector-hints-a-malformed-selector-names-the-form-it-came-closest-to)
4. An option that takes one selector form refuses any other value by naming
   that form, never with the hints of item 3: `--at` takes a record id,
   `record:<hex>`, and `--rev` a git id, `git:<hex>`, `git:sha1:<hex>`,
   `git:sha256:<hex>` or bare hex, each of 12 to 64 lowercase hex digits
   (`--at takes record:<12-64 lowercase hex>, not "HEAD~1"`). A value spelled
   as that form keeps its own reason after the form
   (`--rev takes git:<12-64 lowercase hex>: git id must be lowercase hex`).
   `candidates` stays empty.
   [§DF-option-values](docs/decisions/functional/option-values.md#df-option-values-an-option-value-is-checked-against-the-form-the-option-takes)

### 3. Abbreviation

1. `record`, `object` and `git` ids may be abbreviated to at least 12 hex
   digits when the prefix is unique within the authorized namespace. A prefix
   that matches several ids is ambiguous ([§FS-identifiers.7](requirements.md#7-ambiguity-and-absence)).
2. Work ids never abbreviate, and `erase` takes all 64 digits.
3. Bare hex means a git revision, and only in a repository context: a
   command's `--repo` checkout. Elsewhere it is refused with the spelling to
   retry with, naming `--repo` only where the command takes one:
   `bare hex names a git revision only with --repo; write git:<hex>`, or, for
   `log` and `show`, `bare hex is no log selector; write git:<hex>`.
   [§DF-selector-hints](docs/decisions/functional/selector-hints.md#df-selector-hints-a-malformed-selector-names-the-form-it-came-closest-to)

### 4. Forge ids

`pr:<owner>/<repo>#<n>` uses the scope's `default_forge_host`, and `pr:#<n>`
needs exactly one declared forge repository. Bare `#<n>` and
`<owner>/<repo>#<n>` always refuse with exit 2, listing the typed forms as
candidates.

### 5. Repository context

1. `--repo DIR` names a readable checkout, enrolled or not; git reads it for
   the revision and the blame alone, and it is never matched against the
   scope's repositories, so a clone or worktree answers as the enrolled
   checkout does ([§FS-trace.10](requirements.md#10-resolving-the-query) items 1, 3). Blamed revisions nothing held
   matches answer `no_record` ([§FS-trace.2](requirements.md#2-status-and-exit) item 2).
   [§DF-any-checkout](docs/decisions/functional/any-checkout.md#df-any-checkout-a-line-query-blames-in-any-readable-checkout)
   `--repo REPO-ID` names a logical repository by its `local:<32hex>` id or
   one of its aliases. `--rev GIT-ID` names the revision by its id, never by
   a ref name ([§FS-identifiers.2](requirements.md#2-parsing) item 4). An alias resolves through the scope
   file's `aliases` to that id, and only the id enters an answer; an alias the
   scope file does not declare, or one given with `--store` alone, is
   `selector_invalid`, exit 2.
2. A readable checkout may resolve an omitted revision to its `HEAD`,
   once. The resolved full oid is printed and becomes part of the query.
3. A logical repository id never invents a `HEAD`: a line query against one
   needs `--rev`, and blames the held revision
   ([§FS-trace.10](requirements.md#10-resolving-the-query) item 3). Without a readable checkout, a line query
   that names no logical repository, or names one without `--rev`, is
   `usage`, exit 2, naming the form that works:
   `a line query without a readable checkout needs --repo <REPO-ID|alias> --rev <git-id>`.
   [§DF-line-needs-repository](docs/decisions/functional/line-needs-repository.md#df-line-needs-repository-a-line-query-with-no-checkout-names-its-repository)
4. A path or line missing at the resolved revision is exit 2, never a search
   through history.
5. Each `--code-base REPO` that trace, restore or verify takes names a
   readable git repository; a path that is none is a `usage` error, exit 2,
   before anything is read or written.
   [§DF-option-values](docs/decisions/functional/option-values.md#df-option-values-an-option-value-is-checked-against-the-form-the-option-takes)

### 6. Reader flags

The reader flags `--line`, `--work`, `--pr` and `--message` each select
exactly one entity, as the positional selector would. A reader flag together
with a positional selector, or two reader flags, is exit 2.

### 7. Ambiguity and absence

1. An ambiguous selector is exit 2, and the error lists only authorized
   candidates ([§FS-privacy.2](requirements.md#2-ownership-and-isolation)). An unqualified selector that matches in
   several authorized scopes lists those scopes' names, the values `--scope`
   takes, as `keep` does for a target several scopes declare. [§DF-scope-candidates](docs/decisions/functional/scope-candidates.md#df-scope-candidates-a-cross-scope-ambiguity-lists-the-scopes)
2. An unqualified query that matches nothing in any authorized scope answers
   `no_record` with `scope: null`, and discloses nothing more.
3. An unqualified read with `--at RECORD` probes only the authorized scopes
   whose chain holds RECORD. When no authorized chain holds it, the read is
   `selector_invalid` `--at names no record of the chain`, exit 2, exactly as
   under `--scope` ([§FS-trace.3](requirements.md#3-a-cut)): a mistyped cut never turns held data into
   `no_record` or `bytes_missing`. [§DF-unheld-cut](docs/decisions/functional/unheld-cut.md#df-unheld-cut-a-cut-no-authorized-chain-holds-is-refused)

## FS-cli: thirteen verbs, four global options, five exit codes

### 1. The verbs

Histor has exactly thirteen verbs: `init`, `begin`, `keep`, `link`, `trace`,
`log`, `show`, `restore`, `verify`, `erase`, `reindex`, `hook` and `replica`.
Their forms are [§FS-init](requirements.md#fs-init-create-a-scope-and-its-vault), [§FS-begin](requirements.md#fs-begin-bind-a-work-to-a-launch), [§FS-keep](requirements.md#fs-keep-hold-targets-durably), [§FS-link](requirements.md#fs-link-declare-a-missing-association), [§FS-trace](requirements.md#fs-trace-walk-back-from-anything-to-how-it-was-made), [§FS-log](requirements.md#fs-log-the-records-newest-first), [§FS-show](requirements.md#fs-show-one-record-object-or-entity),
[§FS-restore](requirements.md#fs-restore-export-a-recovery-tree), [§FS-verify](requirements.md#fs-verify-check-a-vault-locally), [§FS-erase](requirements.md#fs-erase-container-aware-erasure-with-a-tombstone), [§FS-reindex](requirements.md#fs-reindex-rebuild-what-is-derived), [§FS-hook](requirements.md#fs-hook-commit-trailers-and-pre-push-custody) and [§FS-replica](requirements.md#fs-replica-custody-copies-at-an-enrolled-home).
`replica` is the one verb added after phase 1, a recorded exception to the
smallest surface. [§DF-replica-verb](docs/decisions/functional/replica-verb.md#df-replica-verb-replica-is-a-thirteenth-verb-in-the-one-binary)

### 2. Global options

1. `--scope S` names the scope by its name.
2. `--store DIR` names a vault directory directly, such as a scope image
   ([§FS-restore.6](requirements.md#6-scope-images)) or a home's replica epoch. A relative `DIR` resolves
   against the current directory, once, before the verb runs. The scope's
   identity then comes from the vault's genesis record. A verb that needs
   the scope file (`begin`, `keep`, `hook`) also needs `--scope`. A write
   (`begin`, `keep`, `link`, `erase`, `hook`) appends only to a vault whose
   records carry its scope file's `scope_id`; one that names another scope's
   vault is `scope_mismatch`, exit 1, and appends nothing, so a mistyped
   vault path never mixes two scopes ([§FS-privacy.2](requirements.md#2-ownership-and-isolation) item 2). A write cannot
   tell a home's replica epoch from a restored origin, which it must write;
   what keeps it off a home epoch is ownership, since only the receiving uid
   can write one ([§FS-replica.3](requirements.md#3-layout-and-staging) item 5).
   [§DF-store-scope](docs/decisions/functional/store-scope.md#df-store-scope-a-write-never-lands-in-another-scopes-vault)
3. `--offline` forbids every network access: no `gh`, no forge request.
   Histor never fetches from git in any mode. `replica send --via` under
   `--offline` is `usage`, exit 2, before its configuration is read;
   `replica send --stdio`, `receive` and `status` open no channel of their own
   and are allowed.
4. `--format text|json` selects the output; `--json` is the same as
   `--format json`, and giving both is exit 2. `--format pr` is accepted only
   by `trace`; elsewhere it is exit 2.

### 3. Which scopes a call may see

1. The authorized scopes of a call are those named, comma-separated, in the
   environment variable `HISTOR_SCOPES`, or every scope file under
   `~/.config/histor/scopes/` when it is unset. This is routing, not
   confinement ([§FS-privacy.5](requirements.md#5-not-confinement)).
2. An explicit `--scope` outside the authorized scopes is exit 2.
3. Without `--scope`, a write resolves the one scope whose declarations own
   its target ([§FS-scope-file.5](requirements.md#5-ownership)); a read resolves exactly one authorized match.
4. A scope the call resolves to by name, through `--scope` or as the one
   authorized scope, is unknown when it has neither a scope file nor a vault:
   `scope_unknown`, exit 2, ahead of item 2, whose `scope_forbidden` is for a
   scope that exists. A known scope whose vault is missing or moved, and a
   call with no authorized scope at all, are `scope_unknown`, exit 1: the call
   is well formed and the store is not where it should be.
   [§DF-scope-unknown](docs/decisions/functional/scope-unknown.md#df-scope-unknown-an-unknown-name-is-a-usage-error-a-missing-vault-is-not)
5. Items 1 to 4 do not apply to `replica`: `receive` and `erase-confirm`
   take their scopes from the enrollment ([§FS-replica.2](requirements.md#2-enrollment)), and `send` and
   `status` from the sender's protected configuration ([§FS-replica.9](requirements.md#9-the-sender)), never
   from `HISTOR_SCOPES` or a scope file. A `--scope` that names no row of that
   configuration is `scope_unknown`, exit 2, before any scope is read.

### 4. Exit codes

| Exit | Meaning |
|---|---|
| 0 | An answered read (complete, partial or no record), or a successful mutation. |
| 1 | An operational or integrity error, a missing or moved vault, a refused custody, or a failed loss write. |
| 2 | A usage error: an ambiguous or invalid selector, a work the scope has not recorded, a path missing at the revision, an unknown or forbidden scope name, a conflicting identity, or an existing destination. |
| 3 | `trace --require-complete`: the answer is partial. |
| 4 | `trace --require-complete`: there is no record. |

`begin` with a command passes its child's exit through instead ([§FS-begin.6](requirements.md#6-exit-codes)).

`replica send` exits 0 only if every scope ends `sent`, `noop` or `held`, 2
for a usage error or a `--scope` that names no configuration row
(`scope_unknown`), and 1 otherwise; `replica status` exits 2 for the same
two. `replica receive` exits 0 after `bye`, or at the end of input that
follows the hello; 1 when a session-level refusal or failure ends it; and 2
for usage. A replica outcome that reuses a code this table gives exit 2
still exits 1, except a usage error, that `scope_unknown` and
erase-confirm's `selector_invalid`, which exit 2: send's per-scope
`identity_conflict` goes only into that scope's `histor.replica.result.v1`
and the process exits 1, and receive's session `refused{scope_forbidden}`
for a retired or unknown uid exits 1.
[§FS-replica.14](requirements.md#14-refusals-and-error-codes)

### 5. The store is never silent about a change

1. Whenever a call changed the store, stdout carries its `histor.result.v1`
   result, receipt included, even when a later step failed and the exit is 1.
   A `HEAD` that moved but could not be fsynced is such a change, reported
   with a null receipt ([§FS-append.2](requirements.md#2-crashes) item 4).
   [§DF-local-verify](docs/decisions/functional/local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports)
   `begin` with a command is the one exception: once its child is launched,
   stdout is the child's ([§FS-begin.4](requirements.md#4-exec)), and begin
   reports what it appended in its report instead
   ([§FS-begin.5](requirements.md#5-keep-on-exit-and-the-report) item 2).
   [§DF-launch-report](docs/decisions/functional/launch-report.md#df-launch-report-a-launch-reports-its-custody-in-its-report-not-on-stdout)
   `replica receive` and `replica send --stdio` are the other exception:
   their stdout is the protocol channel ([§FS-replica.4](requirements.md#4-protocol)), so at most one
   `histor.error.v1` goes to stderr. `receive` sends a `refused` frame first
   when the channel allows. `send --stdio` sends none, since only home sends
   `refused`: it ends a scope it cannot finish with `abort` for a unit in
   progress and `next`, and a failure that ends the session ends its output,
   which home reads as end of input.
2. On error, stderr carries exactly one `histor.error.v1` envelope
   ([§FS-output.5](requirements.md#5-historerrorv1)). When nothing changed, stdout is empty on error.
   `replica send --via` reports per scope instead: once it has started on the
   configured scopes, stdout carries one `histor.replica.result.v1` per scope
   whatever the exit, and stderr is empty. A failure before any scope, such
   as a usage error, an invalid configuration or a held state lock, is the one
   `histor.error.v1`, with stdout empty ([§FS-replica.9](requirements.md#9-the-sender) item 7).
3. On success stderr is empty, but for the one note a line query prints
   when the checkout's file differs from the revision it blamed
   ([§FS-trace.10](requirements.md#10-resolving-the-query) item 3).

### 6. Error codes

The `code` of an error is one of: `usage`, `selector_invalid`,
`selector_ambiguous`, `work_unrecorded`, `path_missing`, `scope_forbidden`,
`scope_unknown`, `identity_conflict`, `destination_exists`, `custody_refused`,
`ownership_unknown`, `inventory_changed`, `bytes_missing`, `disk_full`,
`io_failed`, `loss_write_failed`, `lock_failed`, `source_unavailable`,
`witness_failed`, `not_implemented`, `replica_behind`, `replica_diverged`,
`replica_home_regressed`, `replica_refused`, `origin_rewritten`,
`transport_failed`, `protocol_unsupported`, `protocol_violation`,
`policy_unpinned`, `budget_exceeded`, `unit_too_large`,
`epoch_control_invalid`, `epoch_unaccepted`, `record_rejected`,
`home_suspended`, `origin_file_refused`, or a verify finding code ([§FS-verify.3](requirements.md#3-findings)) when a finding
caused the error. A new code is added here before code emits it. The
replica's codes, from `replica_behind` to `origin_file_refused`, exit 1
([§FS-replica.14](requirements.md#14-refusals-and-error-codes)).

### 7. What is not there

These options do not exist, and passing one is exit 2: `init --root`;
`begin --shell`, `--join` and `--worktree`; `keep --check`, `--session-file`,
`--on-failure` and `--backfill`; `archive:` selectors; `link --note` and a
`for-matter` relation type; `restore --record` and `--run`;
`trace --projection`; `log --kind`; `verify --all-scopes`, `--witness-online`
and `--strict-index`; `replica set-aside` and a `--remote URL` option. Every
one is expressible with what remains, or had one legal value. Histor has no
daemon or listening socket, and handles no SSH key: the transport
authenticates ([§FS-privacy.1](requirements.md#1-no-daemon-before-confinement), [§FS-replica.1](requirements.md#1-roles-and-forms)). [§DF-small-surface](docs/decisions/functional/small-surface.md#df-small-surface-the-smallest-option-set-plus-one)

### 8. Help

1. `histor --help` lists the thirteen verbs, each with one line saying what
   it does, and `histor hook --help` does the same for its two hooks.
   `histor replica --help` lists its subcommands as `hook`'s does.
2. Each verb's `--help` gives every argument and option a line of help,
   including what an option needs beside it, such as `begin --keep-on-exit`
   needing a command and `--rhei`.
3. Help is written for the person running histor: no line of it names a spec
   point.

## FS-output: one text form and four JSON envelopes

### 1. Text

Text output is UTF-8 with LF line endings. It shows full ids (trace rows
abbreviate store and git ids, [§FS-trace.4](requirements.md#4-text)), absolute UTC
times and exact micro-USD. It has no ANSI escapes, no terminal-width wrapping,
no relative times and nothing read from a dirty working tree. An envelope in
text form prints one `<field> <value>` line per scalar field in key order,
then one line per array row: the array's name, a space and the row's
canonical JSON.

### 2. JSON

Every JSON response is one canonical JSON document ([§FS-canonical-json](requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes)),
ending in its single LF.

### 3. histor.result.v1

`{schema, operation, status, record, receipt, items, omitted, findings}`, on
stdout for every mutation and for `restore`.

1. `operation` is the verb's name.
2. `status` is `held`, `held_dependent`, `unheld`, `loss` or `noop`:
   - `noop` when the call appended no record; `record` then names the
     existing record the call matched, if any, and `receipt` is what item 4
     gives for it, so a repeat reports the receipt the first call reported;
   - otherwise the weakest status of the items, in the order `loss`, `unheld`,
     `held_dependent`, `held`;
   - `unheld` for a durable record that holds no target bytes: a genesis,
     bind, declare or erasure record, a warn-policy revision observation, or
     a `keep --all` record that observes custodian refs alone.
3. `record` is the appended or matched `record:<64hex>`, or `null`.
4. `receipt` is `record` when there is at least one item, every item is
   `held` or `held_dependent`, no `bytes_missing` finding reports a target the
   call could not hold ([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 4), and the `HEAD` naming it is durable
   ([§FS-append.2](requirements.md#2-crashes) item 4), and `null` otherwise: a
   result without items, such as init's genesis, a repeated erasure or a
   reindex, confers no custody.
   [§DF-receipt-is-a-record](docs/decisions/functional/receipt-is-a-record.md#df-receipt-is-a-record-a-receipt-is-a-typed-record-id)
   [§DF-noop-receipt](docs/decisions/functional/noop-receipt.md#df-noop-receipt-a-repeat-reports-the-receipt-the-first-call-reported)
5. `items` has one row `{target, status, tree, policy, dependencies}` per
   target, sorted by `target`: its own status, the object id of its tree, the
   object id of its effective policy, and its dependencies as
   `{custodian, repository, base}` rows.
6. `findings` has rows `{code, record, object, detail}`, sorted as
   [§FS-verify.3](requirements.md#3-findings) sorts them.
7. `omitted` repeats the `omitted` rows of the appended or matched record's
   body ([§FS-objects.3](requirements.md#3-omissions)), each `{path|path_b64, reason}` with the tree's path,
   and is empty when there is no record or nothing was left out. The held
   paths are one read away: `histor show <tree> --json` lists each with its
   mode, size and object id, the SHA-256 of its bytes.
   [§DF-receipt-lists-omissions](docs/decisions/functional/receipt-lists-omissions.md#df-receipt-lists-omissions-a-receipt-lists-what-it-left-out)

### 4. histor.verify.v1

`{schema, scope, head, status, findings, witness}`. `head` is the record
`HEAD` names, even one that fails its checks, and `null` only when `HEAD`
itself is missing or malformed. `status` is `ok` or
`failed`; `witness` is `{state, seq, head, authenticated}`, where
`authenticated` is `true` only when the pinned verifier accepted the
checkpoint ([§FS-witness.4](requirements.md#4-verifying)).

### 5. histor.error.v1

`{schema, operation, exit_code, code, detail, candidates}`, on stderr, in
canonical JSON whatever `--format` says. `operation` is the verb's name, as in
[§FS-output.3](requirements.md#3-historresultv1) item 1: a step a verb takes on
another's terms, such as begin's keep on exit, still fails as that verb. A
command line histor cannot parse fails as the verb it selects, its first
argument that is neither an option nor a global option's value, so
`histor --scope show log --limit x` fails as `log`, never as `show`; one that
selects no verb fails as `histor`. `candidates` lists authorized typed
selectors for an ambiguous or malformed selector, the authorized scope names
when the ambiguity is between scopes ([§FS-identifiers.7](requirements.md#7-ambiguity-and-absence)), and is empty
otherwise: a refusal that is not about the selector, such as `scope_forbidden`
or a target that cannot be held, says what it needs in `detail`; a `usage`
refusal names the argument it is missing or the values an option accepts. [§DF-error-candidates](docs/decisions/functional/error-candidates.md#df-error-candidates-candidates-are-for-the-selector-alone)

### 6. Other schemas

`histor.trace.v1` is [§FS-trace.5](requirements.md#5-json), `histor.log.v1` is [§FS-log.2](requirements.md#2-output), the begin
report is [§FS-begin.5](requirements.md#5-keep-on-exit-and-the-report), `histor.dry-run.v1` is [§FS-keep.7](requirements.md#7-reconciling-a-scope) and `histor.publish.v1`
is [§FS-witness.3](requirements.md#3-publishing).

The replica's: `histor.replica.v1`, the wire, is [§FS-replica.4](requirements.md#4-protocol);
`histor.replica.result.v1`, the sender's result, `histor.sender.v1`, its
configuration, `histor.sender-state.v1`, its state, and
`histor.replica.status.v1`, its status, are [§FS-replica.9](requirements.md#9-the-sender);
`histor.home.v1`, the enrollment, is [§FS-replica.2](requirements.md#2-enrollment);
`histor.replica.ledger.v1`, a ledger line, is [§FS-replica.7](requirements.md#7-ledger);
`histor.replica.repair.v1`, the repair list, is [§FS-replica.8](requirements.md#8-repair);
`histor.ack.v1`, the acknowledgement, is [§FS-replica.10](requirements.md#10-erasure-at-home); `histor.epoch.v1`,
the epoch control record, is [§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records); and `histor.resume.v1` is
[§FS-replica.13](requirements.md#13-limits-and-suspension). `histor.home.control.v1` names the host's control log, a site
format histor never reads or writes.

## FS-init: create a scope and its vault

`histor init S [--plan-root DIR]... [--repo DIR]... [--sources agents|rhei|both]`

### 1. What it creates

1. The vault `~/.local/share/histor/<S>/`, or `--store DIR`, laid out as
   [§FS-vault](requirements.md#fs-vault-a-directory-readable-in-ten-years-without-histor), with its genesis record ([§FS-records.3](requirements.md#3-genesis-and-links)) and `HEAD`.
2. The scope file `~/.config/histor/scopes/<S>.toml` ([§FS-scope-file](requirements.md#fs-scope-file-one-owners-declarations)) with a
   fresh random `scope_id`, `name = S` and the generic defaults.
3. Each `--plan-root DIR` is added, as an absolute path, to the plan roots of
   one origin named `local` with a fresh id. Each `--repo DIR` is enrolled as a
   repository with a fresh `local:<32hex>` id, its canonical path and no
   aliases: init reads no remote ([§FS-scope-file.5](requirements.md#5-ownership) item 4).
   A plan root needs rhei enrolled ([§FS-scope-file.3](requirements.md#3-keys) item 5): a new scope
   with `--plan-root` and a `--sources` that does not enroll rhei refuses,
   exit 2 with `usage`, and writes nothing. [§DF-origin-needs-rhei](docs/decisions/functional/origin-needs-rhei.md#df-origin-needs-rhei-a-scope-holds-a-rhei-root-only-when-it-enrolls-rhei)
4. `--sources` selects the enrolled sources ([§FS-scope-file.3](requirements.md#3-keys)); without it no
   source is enrolled.

`S` is lowercase ASCII letters, digits and `-`, starting with a letter;
anything else is exit 2.

### 2. Repeats and conflicts

Repeating an identical init is exit 0 with status `noop`: the existing scope
file and vault match every requested setting, and `scope_id` is not minted
again. `record` is the genesis and `receipt` is `null`, as on creation
([§FS-output.3](requirements.md#3-historresultv1)). A scope file or vault that exists with a different identity or setting
is exit 2 with `identity_conflict`, and nothing is changed. A scope file that
is there but cannot be read is never taken for absent.

Two inits of one scope at once end as one scope. Init writes the scope file
only where there is none, so it never replaces one a concurrent init wrote
after it looked: it then matches that file as a repeat does, taking its
`scope_id`, or refuses as above. Its genesis is written under the vault's
lock, and an init that finds the genesis another wrote first matches it the
same way. So the scope file and the vault never name different scopes, and
two identical inits both exit 0 with the one genesis.

### 3. What it never does

Init installs no hooks and writes no repository configuration. [§FS-refusals.2](requirements.md#2-five-refusals)

## FS-begin: bind a work to a launch

`histor begin [--rhei ROOT] [--repo DIR] [--work W] [--keep-on-exit] [--report NEW-FILE] [-- CMD ARG...]`

A binding is explicit at each covered launch and checked against the
worktree. [§DF-explicit-binding](docs/decisions/functional/explicit-binding.md#df-explicit-binding-a-work-is-bound-explicitly-at-each-covered-launch)

### 1. The binding environment

1. The launcher sets `HISTOR_WORK=<work id>` and
   `HISTOR_WORKTREE=<canonical git top-level>` in the child's process
   environment. The top-level is that of `--repo DIR`, or of the current
   directory; with no git top-level, begin is exit 2.
2. Nothing persists in repository configuration, and a nested child's binding
   never changes its parent's.
3. Every begin appends one `bind` record, which is one launch: its work, its
   worktree, its enrolled repository or `null` and, with `--rhei`, its root.
   That record relates the root `part-of` the work with basis `declared`, so
   a later keep of the root without `--work` still reaches the work, and trace
   of the work lists the root. Trace shows each launch on its work's node
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads)). [§DF-bound-root-is-part-of-its-work](docs/decisions/functional/bound-root-is-part-of-its-work.md#df-bound-root-is-part-of-its-work-a-root-bound-by-begin-is-part-of-its-work)
4. The scope a begin binds in must not leave the worktree to another owner:
   when another authorized scope enrolls the worktree's repository and the
   bound scope does not, begin refuses with `scope_forbidden`, exit 2, names
   that scope in its detail with candidates empty, and binds nothing
   ([§FS-scope-file.5](requirements.md#5-ownership), [§FS-output.5](requirements.md#5-historerrorv1)). A
   worktree no scope enrolls still binds, in the scope that declares the
   `--rhei` root or, without `--rhei`, in the scope `--scope` names, with
   repository `null`, and its commits carry the trailer by the
   `commit_trailer` of the scope that recorded the bind
   ([§FS-hook.1](requirements.md#1-commit-msg) item 1). With neither,
   nothing declares the launch: begin refuses with `ownership_unknown`,
   exit 1, and binds nothing.

### 2. Which work

| Situation | Behavior |
|---|---|
| `--rhei ROOT` | Reuses the work already bound to that enrolled root, across detached retries and runs; the first bind of a root mints it, once: the root's work is read again under the vault's lock before the bind is appended, so of two first begins at once the one that minted after the other bound the root binds that work instead, and a `--work E` bound to a root bound meanwhile refuses as the conflicting join below. A ROOT that is not a rhei root ([§FS-workspace.1](requirements.md#1-what-a-rhei-root-keeps)) is a `usage` error, exit 2, exactly as `keep` says of it, and binds nothing. |
| `--work E` | Deliberately joins E, even from another worktree, and records a separate launch. E must be a work the scope has recorded, as a link endpoint must ([§FS-link](requirements.md#fs-link-declare-a-missing-association) item 2); otherwise begin refuses with `selector_invalid`, exit 2, and binds nothing. |
| Neither | Mints a fresh work F, even when `HISTOR_WORK=E` is inherited. |
| `--rhei ROOT --work E`, with ROOT bound to another work | Refuses the conflicting join, exit 2. |
| A new root at a reused path | Binds the new root's work: a root is its identity, not its path. |
| A deliberately unbound child (`env -u HISTOR_WORK -u HISTOR_WORKTREE`) | No binding, so no trailer. |
| An unwrapped shell with no binding | No trailer. |
| An old raw process still inheriting E in the same tree | A documented residual risk, not prevented. |

### 3. Bind only

Without a command, begin prints `W` and a newline, or with `--json` one
`histor.result.v1` whose single item has `W` as its target and the status
`unheld`. `--keep-on-exit` and `--report` are refused there, exit 2.

### 4. Exec

With `-- CMD ARG...`, begin runs the command once under the binding. It leaves
the child's stdin, stdout and stderr untouched and forwards the signals it
receives to the child, but not one the child already received: a signal the
terminal sends (Ctrl-C's SIGINT, Ctrl-\'s SIGQUIT, a hangup's SIGHUP) goes to
the whole foreground process group, so while the child is still in begin's
process group begin does not forward it and the child receives it once, as it
would without begin. The hangup the kernel sends a session leader reaches the
leader alone, so begin forwards it when it leads its session
([§DF-terminal-signals](docs/decisions/functional/terminal-signals.md#df-terminal-signals-begin-does-not-forward-what-the-terminal-already-sent-the-child)). A signal begin would forward that reaches it while it
starts the child, before it knows the child's process id, is held and
forwarded once it does, so the timing of the launch loses none. A signal begin inherits as ignored (`nohup`'s SIGHUP, a
script's `trap '' INT`) it does not receive, so it neither catches nor forwards
it, and the child inherits it ignored, as it would without begin. Once the
child is launched begin writes nothing to stdout: its report carries what it appended
([§FS-begin.5](requirements.md#5-keep-on-exit-and-the-report) item 2). A detached launch, such as `rhei run --headless`, is
never terminal custody: the driver captures the terminal run later with
`keep`.

### 5. Keep on exit and the report

1. `--keep-on-exit` keeps the bound root (`rhei:ROOT`) with the work after the
   child exits, exactly as [§FS-keep](requirements.md#fs-keep-hold-targets-durably) would. It keeps the root it bound: when
   that directory is gone, or another directory stands at its path
   ([§FS-workspace.1](requirements.md#1-what-a-rhei-root-keeps)), nothing of it can be held, so the capture fails with
   `bytes_missing`, appends nothing and begin exits 1 ([§FS-begin.6](requirements.md#6-exit-codes) item 4);
   a bound root is never held empty. [§DF-bound-root-must-exist](docs/decisions/functional/bound-root-must-exist.md#df-bound-root-must-exist-a-bound-root-the-child-removed-is-a-failed-capture)
2. `--report NEW-FILE` writes the report as canonical JSON
   `{schema: "histor.begin.v1", work, record, child_exit, capture_status, capture_record, receipt, loss_record}`:
   the bind record, the child's exit (128 + N for a signal N), the keep status
   or `failed` or `null` when no capture was requested, the capture's `record`
   and `receipt` exactly as keep's result gives them
   ([§FS-output.3](requirements.md#3-historresultv1) items 3 and 4), `null`
   when no capture was requested or it appended and matched nothing, and the
   id of a `loss` record or `null`. A driver cites the custody it obtained by
   `receipt`.
   [§DF-launch-report](docs/decisions/functional/launch-report.md#df-launch-report-a-launch-reports-its-custody-in-its-report-not-on-stdout)
3. NEW-FILE must not exist and must lie outside every source workspace;
   otherwise begin is exit 2 before spawning.

### 6. Exit codes

1. A prelaunch failure exits 1 or 2 without spawning.
2. A command that cannot be spawned leaves its bind appended, so begin prints
   what bind only prints ([§FS-begin.3](requirements.md#3-bind-only)) and the change reports
   ([§FS-cli.5](requirements.md#5-the-store-is-never-silent-about-a-change)); it keeps nothing, writes no report and exits 1.
3. After launch, the child's nonzero exit or signal wins.
4. A successful child whose requested capture failed exits 1.
5. Otherwise the exit is 0. A child's exit 3 is never a trace status.

## FS-hook: commit trailers and pre-push custody

### 1. commit-msg

`histor hook commit-msg MSGFILE` prints the whole proposed message to stdout.
It writes nothing, MSGFILE included; the composing hook writes the output
back.

1. It appends `Histor-Work: <W>` with
   `git interpret-trailers --no-divider --if-exists addIfDifferent` only when
   `HISTOR_WORK` is a well-formed work id, `HISTOR_WORKTREE` is set, the
   commit's canonical git top-level equals it, and the bound scope's
   `[links] commit_trailer` is true. The bound scope is the authorized scope
   that enrolls that top-level ([§FS-scope-file.5](requirements.md#5-ownership)); when none does, it
   is the scope, the one `--scope` names or else one of the authorized
   scopes, whose vault records the work, as a bind through a root records
   it ([§FS-begin.1](requirements.md#1-the-binding-environment) item 4). No such scope, or several, adds no trailer.
   [§DF-unenrolled-trailer](docs/decisions/functional/unenrolled-trailer.md#df-unenrolled-trailer-a-commit-no-scope-enrolls-follows-the-scope-that-recorded-its-work)
   A message whose last line has no newline, as `git merge --no-edit` writes
   it, gets one first, so the trailer starts its own paragraph and git parses
   it as a trailer rather than as part of the subject or body. A `---` line
   is body, as `git commit --trailer` and `%(trailers)` read a commit
   message, so the trailer goes in the final trailer block below it, never
   above it. [§DF-trailer-past-divider](docs/decisions/functional/trailer-past-divider.md#df-trailer-past-divider-the-trailer-goes-past-a-----line-in-the-message)
2. Otherwise it prints the message unchanged. So does a message git aborts
   as empty under its default cleanup: nothing above any scissors line but
   blank lines and lines starting `Signed-off-by: `, which git's own test for
   an empty message skips, as `git commit -s` leaves an untouched message,
   and comment lines too when git runs an editor
   (`git stripspace --strip-comments`); git tells a hook it runs none by
   setting `GIT_EDITOR=:`, and then keeps comment lines. Git still aborts
   such a commit, as it does unbound, instead of committing the trailer
   alone, and a message it commits as written, as
   `git commit -m '#42 fix the parser'`, gets the trailer. [§DF-empty-message](docs/decisions/functional/empty-message.md#df-empty-message-an-empty-commit-message-stays-empty-under-a-binding)
   A comment line, and the scissors line, start with the comment string the
   calling git uses: `core.commentChar` or `core.commentString` as that git's
   own configuration sets them, its global and system files and a `git -c`
   included, and `#` when none does or the value is `auto`. The hook reads
   these two keys, and no other, as the calling git does, so a comment-only
   message under `core.commentChar = ;` stays empty and git aborts it, and
   under `git commit -v` the trailer goes above that git's scissors line,
   never below it where git cuts it away. [§DF-hook-comment-string](docs/decisions/functional/hook-comment-string.md#df-hook-comment-string-the-commit-msg-hook-reads-comments-with-the-comment-string-of-the-git-that-runs-it)
3. Existing trailers are preserved, and one joined harness exiting closes
   nothing. When it appends, a well-formed `Histor-Work:` line where git
   parses no trailer moves into the trailer block the same way, so the
   commit joins that work too: one in the body, a paragraph between the
   subject and the last one, where a `squash` leaves the earlier commit's
   trailer, and one indented by exactly four spaces in a paragraph below
   the subject indented so throughout, the last included, as
   `git merge --squash` quotes each squashed commit's message. The subject
   and the last paragraph otherwise stay as written, and a paragraph the
   move leaves empty goes with it. [§DF-squash-trailers](docs/decisions/functional/squash-trailers.md#df-squash-trailers-a-trailer-left-in-the-body-moves-into-the-trailer-block)
4. Exit 0, or 1 when MSGFILE cannot be read. A bound commit, `HISTOR_WORK`
   well formed and `HISTOR_WORKTREE` its top-level, that gets no trailer
   while a scope it consults, the one `--scope` names or an authorized one,
   cannot be loaded, as a scope file that is not valid TOML, or is a replica
   epoch whose control fails, the scope that enrolls the top-level or one
   whose vault it reads for the work ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 5), is still not
   blocked: it prints the message unchanged and exits 0, and stderr carries
   one `histor.error.v1` envelope with `exit_code` 0, the refusal the first
   such scope would get from any verb: one naming its scope file and the
   error, or `epoch_control_invalid`.
   [§DF-hook-unreadable-scope](docs/decisions/functional/hook-unreadable-scope.md#df-hook-unreadable-scope-a-binding-lost-to-an-unreadable-scope-is-reported-not-silent)
5. commit-msg runs only where git runs it: for `git commit`, `--amend`
   included, for the merge commit `git merge` or `git pull` writes, unless
   `--no-verify` is given, and for a `reword` in `git rebase -i`. Every other
   command under a binding writes its commits without the binding's trailer:
   `git cherry-pick` and `git revert`, edited or not, `git rebase` replays,
   `squash` and `fixup` included, and `git am`. A replay keeps the trailers
   its message already carries; a `squash` keeps the earlier message's in
   its body, which the covered form moves (item 3). The covered form makes
   each commit with `git commit` under the binding:
   - a backport: `git cherry-pick --no-commit X && git commit -C X`, which
     keeps both works' trailers once each;
   - a revert: `git revert --no-commit X && git commit --no-edit`, which
     keeps git's `Revert "…"` message;
   - a rebase: `git rebase --exec 'git commit --amend --no-edit' BASE`, or a
     `reword` for one commit;
   - a squash merge: `git merge --squash X && git commit --no-edit`, which
     moves the trailers git quotes from X's commits (item 3); committed
     unbound, the squash keeps them quoted and joins none of their works;
   - anything else, `git am` included: `git commit --amend --no-edit` on the
     commit it wrote.

### 2. pre-push

`histor hook pre-push REMOTE URL` reads git's raw ref-update tuples on stdin,
`<local-ref> <local-oid> <remote-ref> <remote-oid>` per line, and never
pushes.

1. It keeps every replaced or deleted remote head as a `superseded` revision
   ([§FS-revisions](requirements.md#fs-revisions-reviewed-produced-and-superseded-code-is-held)): the object the remote named, so a replaced
   annotated tag is kept as the tag object ([§FS-revisions.4](requirements.md#4-bundles) item 4). A
   head that does not peel to a commit, an annotated tag on a blob or a
   tree, a tree or a blob, is kept the same way, as git bundles it: the
   bundle's head is that object, self-contained, and it carries no commit.
   [§DF-push-any-object](docs/decisions/functional/push-any-object.md#df-push-any-object-a-pushed-head-is-kept-whatever-object-it-is) A
   tuple whose remote oid is not all zeros names a deleted head when its
   local oid is all zeros, and a replaced head unless the remote oid is a
   commit that is an ancestor of the local oid: a fast-forward leaves that
   head on the ref, so nothing is kept for it.
   [§DF-push-fast-forward](docs/decisions/functional/push-fast-forward.md#df-push-fast-forward-a-fast-forward-push-keeps-nothing)
   Both object formats are handled: 40 or 64 zeros. With a bound work W, the
   record's `work` array names W and each kept head H is related as
   `W rewrites H` with basis `declared`, never `part-of`: a push asserts
   nothing about which work produced H, which stays whatever earlier records
   say: trace of H names W as the work that rewrote it, never as H's work
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 1). [§DF-push-rewrites](docs/decisions/functional/push-rewrites.md#df-push-rewrites-a-push-relates-a-replaced-head-to-the-pushing-work-by-rewrites)
2. It reads the complete stdin; a forwarding hook passes it unchanged. A
   pre-commit stage cannot substitute for it, because it skips deletion tuples
   and selects at most one ref. It reads the tuples as git's bytes: a ref
   name need not be UTF-8, as git allows any byte from 0x80 up in one, so
   such a name never stops the push, and a kept head records it in its
   `observed_on` as the other ref readers do ([§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles) item 2).
   [§DF-push-reads-ref-bytes](docs/decisions/functional/push-reads-ref-bytes.md#df-push-reads-ref-bytes-the-pre-push-hook-reads-its-tuples-as-gits-bytes)
3. When a remote head's objects are missing locally (unknown ancestry), it
   refuses with exit 1 under `on_failure = "refuse"`, which stops the push,
   and its `detail` names the way past ([§FS-output.5](requirements.md#5-historerrorv1)): fetch `REMOTE` and push
   again, which keeps the head, or set `on_failure = "warn"`. Under `warn` it
   records a durable unheld observation and exits 0. The
   observation names the head as an unheld item with its `observed_on` refs,
   so trace of that head reaches it ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 2).
4. A repository that no scope enrolls is not histor's: exit 0, nothing kept.
5. A scope whose scope file is there but cannot be loaded, as one that is
   not valid TOML or names an unknown key ([§FS-scope-file.3](requirements.md#3-keys) item 3), may be the
   one that enrolls the repository. So when no loadable scope enrolls it and
   the push replaces or deletes a remote head, the hook refuses with the
   refusal any verb gives the first such authorized scope, exit 2, which
   stops the push, keeps nothing, and adds to the `detail` the way past: fix
   the scope file and push again. Its `on_failure` cannot be read, so it is
   read as the default, `refuse` ([§FS-scope-file.2](requirements.md#2-generic-defaults) item 3), as `--scope`
   naming that scope already refuses. A push that replaces no remote head
   passes as item 4 says, and a scope with no scope file enrolls nothing.
   [§DF-push-unreadable-scope](docs/decisions/functional/push-unreadable-scope.md#df-push-unreadable-scope-a-push-that-would-lose-a-head-stops-while-a-scope-that-may-enroll-it-cannot-be-read)

## FS-keep: hold targets durably

### 1. Forms

The five forms are mutually exclusive; mixing them is exit 2.

| Form | What it does |
|---|---|
| `keep TARGET... [--repo DIR] [--work W] [--as reviewed\|produced\|superseded] [--review ID] [--supersedes GIT-ID] [--observation ID] [--require-held\|--allow-loss REASON]` | Holds the targets. |
| `keep --archive TAR --run RUN-ID --digest MANIFEST-SHA` | Holds one native rhei archive byte-for-byte ([§FS-keep.6](requirements.md#6-native-archives)). |
| `keep --all [--publish-witness] [--dry-run]` | Reconciles one scope ([§FS-keep.7](requirements.md#7-reconciling-a-scope)). |
| `keep --publish-witness` | Publishes a witness checkpoint only ([§FS-witness.3](requirements.md#3-publishing)). |
| `keep --dispose DIR [--work W] [--require-held\|--allow-loss REASON]` | Whole-boundary custody before a deletion; deletes nothing ([§FS-workspace.2](requirements.md#2-disposal)). |

### 2. Targets

1. An enrolled `rhei:` identity, or a local root path that resolves to one.
2. A qualified `session:` id. A named session still needs phase-1 accounting
   authorization: one that no ingested root's accounting names is refused,
   exit 1, unless the call names `--work W`. Then a session of an origin the
   scope declares, whose harness the scope gives locators, is kept as an
   unrecorded session of W, as a commit's ledger names a session rhei's
   accounting does not. A session resolves first to the scope whose roots'
   accounting names it, with or without `--work`, and an explicit scope
   never keeps as unrecorded a session another scope's accounting names
   ([§FS-scope-file.5](requirements.md#5-ownership) item 2). Only a session no authorized scope's
   accounting names resolves by W, to the scope that records W; one a scope
   could keep while none records W is refused `work_unrecorded`, exit 2.
   [§DF-unrecorded-session-resolves-to-its-work](docs/decisions/functional/unrecorded-session-resolves-to-its-work.md#df-unrecorded-session-resolves-to-its-work-a-session-resolves-to-the-scope-naming-it-and-only-then-to-the-scope-recording-its-work) [§FS-sources.3](requirements.md#3-sessions-in-phase-1) [§DF-unrecorded-session-is-kept-for-its-work](docs/decisions/functional/unrecorded-session-is-kept-for-its-work.md#df-unrecorded-session-is-kept-for-its-work-a-session-no-accounting-names-is-kept-when-a-keep-names-its-work-and-answers-for-it-as-unrecorded)
3. A `mail:` id, once its phase starts; in phase 1 it is `not_enrolled`.
4. A typed `pr:` id, with an optional `--from-json FILE` holding the forge's
   pull-request JSON; without it, `gh` is asked, and under `--offline` the
   target is refused with `source_unavailable`, exit 1. [§FS-sources.6](requirements.md#6-forge)
5. A git revision or local ref, with a readable `--repo`.

### 3. Roles and options

1. `--as` takes `reviewed`, `produced` or `superseded`, applies to git targets
   only, and defaults to `produced`. [§FS-revisions.1](requirements.md#1-roles)
2. `--review ID` requires `--as reviewed`, and binds ID to one commit
   ([§FS-revisions.1](requirements.md#1-roles) item 4).
3. `--supersedes GIT-ID` requires exactly one git target with role `produced`
   in the same repository, and writes the revision and its predecessor
   declaration in one append. A revision never supersedes itself: a GIT-ID
   that resolves to the target's own commit declares a rewrite that changed
   nothing, so the keep is the target's plain `produced` keep, with no
   `superseded` item and no `supersedes` relation. [§DF-review-start-custody](docs/decisions/functional/review-start-custody.md#df-review-start-custody-reviewed-code-is-held-from-the-start-of-its-review) [§DF-noop-rewrite-supersedes-nothing](docs/decisions/functional/noop-rewrite-supersedes-nothing.md#df-noop-rewrite-supersedes-nothing-a-rewrite-that-changed-nothing-declares-no-predecessor)
4. `--observation ID` names the caller's observation identity for idempotency
   ([§FS-append.3](requirements.md#3-idempotency)).
5. `--work W` associates the work: the record's `work` array names it and
   each item is `part-of` it with basis `declared`, the assertion trace and
   restore reach the item by ([§FS-trace.9](requirements.md#9-what-the-walk-reads)). It belongs to `--dispose` as
   well, so a disposal names the work begun in its worktree. `HISTOR_WORK` is
   never read implicitly by `keep`. W is any well-formed work id, as phase 1
   has always taken it: a W the scope has not recorded is recorded by the
   record the keep appends, a `capture` or `loss` that retains a policy and
   names W in its `work` array ([§FS-link](requirements.md#fs-link-declare-a-missing-association) item 2), so a keep, like a `begin`, brings a work
   into the scope. A malformed id is `selector_invalid`, exit 2. Only a
   session no accounting names needs a W that some scope records already
   ([§FS-keep.2](requirements.md#2-targets) item 2). A work a keep records this way, as one a
   commit's copied trailer names, has no root, launch or session of its own
   until a `begin` or another keep gives it one: trace grades it on its own
   parts, so it is a gap of every answer that reaches it whose policy
   requires one of those, never covered by a sibling work's rows
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 6), and a block line naming it joins its pull request
   only when something besides the block ties them ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 7).
   [§DF-keep-work-is-recorded](docs/decisions/functional/keep-work-is-recorded.md#df-keep-work-is-recorded-keep---work-records-the-work-it-names-on-first-use-as-before)
6. `--require-held` exits 1 unless every item is `held` or `held_dependent`.
   `--allow-loss REASON` turns bytes that cannot be held into a durable `loss`
   record ([§FS-workspace.3](requirements.md#3-loss)). Giving both is exit 2,
   and so is a REASON that is empty or only whitespace, since the reason is
   the `loss` gap's detail ([§DF-loss-is-a-gap](docs/decisions/functional/loss-is-a-gap.md#df-loss-is-a-gap-a-recorded-loss-stays-a-gap-in-every-answer-that-reaches-it)).

### 4. One call, one record

A keep call appends at most one record, of kind `capture` (or `loss`), whose
tree holds every target under one top-level directory named by the target's
canonical selector with `/` and `%` percent-encoded. A call whose every target
matches an existing observation appends nothing and answers `noop` with the
existing receipt: its identity is an earlier record's, or it adds no details
beyond its items and each item's identity is an item of one earlier record of
the same kind, such as a root `keep --all` held beside others ([§FS-keep.9](requirements.md#9-the-capture-record)
item 1). [§FS-append.3](requirements.md#3-idempotency) That earlier record must be the newest record that
observes each of the call's targets, a record observing a target when one of
its `details.items` rows names it, whatever its kind or status: an
observation equal to an older one, after a newer one of the same target
differed, is appended again. A root or a disposal kept as A, then B, then A
again appends A anew, so restore's `workspace/latest` lays out A
([§FS-restore.2](requirements.md#2-layout) item 2), and an unchanged target still answers `noop`.
[§DF-a-repeat-is-of-the-newest-observation](docs/decisions/functional/a-repeat-is-of-the-newest-observation.md#df-a-repeat-is-of-the-newest-observation-a-keep-repeats-only-the-newest-observation-of-each-of-its-targets) So is a pull request's
observation: a description restored to its earlier text is appended again,
so the newest observation is always the forge's latest answer
([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 7). [§DF-pr-works-follow-the-newest-observation](docs/decisions/functional/pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one)

### 5. Strictness

Only revision capture may follow a scope's `on_failure = "warn"`: success then
requires a durable unheld observation and `receipt: null`. An explicit
`--require-held` or `--allow-loss` replaces `warn` for that call, so a
revision that cannot be held refuses or is lost exactly as under `refuse`
([§FS-workspace.3](requirements.md#3-loss)). Workspace, session,
archive and disposal custody are always strict: what cannot be held refuses,
exit 1. [§FS-workspace.4](requirements.md#4-strict-custody) The one exception is a session `keep --all` cannot locate or
may not take, which it reports instead ([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 4).
The refusal's detail names each target that could not be held;
its candidates stay empty ([§FS-output.5](requirements.md#5-historerrorv1)). A `--scope` naming a scope that does not
own the target is `scope_forbidden`, exit 2, whose detail names the
authorized scopes that do. A target whose bytes are a withheld carried hash of
a restored replica epoch ([§FS-restore.6](requirements.md#6-scope-images)) is refused `erased`, exit 1, as an
erased one is ([§FS-erase.3](requirements.md#3-rules) item 2).

### 6. Native archives

1. `--archive TAR --run RUN-ID --digest MANIFEST-SHA` holds the tar
   byte-for-byte. Its whole-file SHA-256 is the object id.
2. `--digest` is the native evidence-manifest digest, the value
   `rhei verify --digest` takes, never the tar's hash. Histor runs the native
   verifier with it; a rejection is `native_verify_failed`, exit 1, and passing
   the tar's own hash fails that way. The verifier reads a private copy of the
   bytes histor read and holds, staged in the vault's `tmp/` and removed
   afterwards, never the live path: a tar swapped on disk meanwhile cannot be
   the one verified while the original is recorded as verified. The copy is
   staged and verified under the vault's lock, as every staging is
   ([§FS-append.2](requirements.md#2-crashes) item 1), so a writer that comes meanwhile waits rather than
   reclaiming the copy, and a sound archive is never recorded `unsupported`
   because another keep ran beside it.
3. Evidence the installed native verifier does not support becomes
   `unsupported` coverage, never a failed keep.
4. The verification state, `verified` or `unsupported`, is part of the
   capture's inventory and so of its identity ([§FS-keep.9](requirements.md#9-the-capture-record)): a keep under the
   same state reuses the earlier record, and a keep whose native verification
   improved appends a new one. [§DF-archive-verification-identity](docs/decisions/functional/archive-verification-identity.md#df-archive-verification-identity-an-archives-verification-state-is-part-of-its-identity)
5. The keep registers the tar's containment ([§FS-erase.4](requirements.md#4-registered-containment)): one
   `details.contains` row `{container, member}` per distinct regular-file
   member, the member being the SHA-256 of its bytes, so erasing a member
   takes the whole tar. A member of a type tar does not know is a regular
   file, as POSIX has tar extract it. A member that itself reads as a tar is listed the
   same way, its own members' rows naming it as their container, at any
   depth, so the closure reaches the held tar from a member nested in it; a
   member that does not read as a tar is only bytes.
   [§DF-nested-archive-containment](docs/decisions/functional/nested-archive-containment.md#df-nested-archive-containment-a-tar-inside-a-kept-tar-registers-its-members)
   Bytes histor cannot read as a tar are refused
   `native_verify_failed`, exit 1, verifier or not: a held archive whose
   members are unknown would let a member outlive its erasure. So is a tar
   holding, at any depth, a member whose stored bytes are not the file's: a
   sparse member (type `S` or pax `GNU.sparse.*` records) or a multi-volume
   continuation (type `M`), and so is one with a non-zero byte after its
   end-of-archive block, where a concatenated tar that `tar -i` extracts may
   sit.
   [§DF-unlistable-archive-members](docs/decisions/functional/unlistable-archive-members.md#df-unlistable-archive-members-a-tar-with-a-sparse-member-is-refused)
   A tar with an
   erased member is refused `erased`, exit 1, checked again under the lock:
   holding it would re-import the erased bytes inside it
   ([§FS-erase.3](requirements.md#3-rules) item 2), and archives are held whole, never repacked.

### 7. Reconciling a scope

1. `keep --all` keeps every target the scope file enrolls: each rhei root under
   each origin's plan roots, the sessions those roots' accounting names, an
   observation of each declared custodian ref, the commits that carry a work
   the scope holds, and, with a forge source and not `--offline`, the pull
   requests that carry a work the scope holds. A commit carries a work when it
   is reachable from a ref or a worktree's `HEAD` of a declared checkout of an
   enrolled repository, as `git log --all` walks them, and one of its
   `Histor-Work:` trailers names a work some record of the scope names. Each
   is kept `produced`, so its trailer joins it to that work
   ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 4); a checkout that cannot be read adds none. A
   landed copy among them is graded through the head its pull request merged
   from, and a commit a held bundle carries through that bundle's target
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 6).
   [§DF-reconcile-keeps-trailered-commits](docs/decisions/functional/reconcile-keeps-trailered-commits.md#df-reconcile-keeps-trailered-commits-keep---all-holds-the-commits-that-carry-a-work-the-scope-holds)
   A forge source is `[sources] forge`. The pull requests that carry a work
   are those the scope holds: each `pr:` target of a declared repository whose
   newest observation's block names a work some record of the scope names
   ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 5) and whose state is not `MERGED`.
   Each is asked of the forge again ([§FS-sources.6](requirements.md#6-forge) item 1) and kept as
   `keep pr:…` keeps it, so one merged after its last keep has its merge
   commit and landing recorded. Histor never searches the forge for a pull
   request it does not hold. One the forge cannot answer, or answers with
   invalid JSON or an object describing another pull request, adds no item:
   its earlier observation stays the held one, and the result carries a
   `source_unavailable` finding naming it, which withholds nothing.
   [§DF-reconcile-reasks-unmerged-prs](docs/decisions/functional/reconcile-reasks-unmerged-prs.md#df-reconcile-reasks-unmerged-prs-keep---all-asks-the-forge-again-for-each-held-pull-request-not-yet-merged)
   The custodian observation is the record's `details.custodian_refs`: one
   `{custodian, repository, ref, oid}` row per tip, read and expanded as
   [§FS-revisions.5](requirements.md#5-choosing-a-base) items 1-2 read and expand them, custodians in
   declaration order. It is part of the record's identity, so a
   scope whose only target is a custodian appends a record without items,
   status `unheld` and receipt `null`, and a repeat at the same tips reuses it; with
   no tip read and nothing else to keep, the call is a `noop`.
2. It works on one scope per call; the caller iterates scopes.
3. `--dry-run` copies nothing and reports only authorized locator counts:
   `{schema: "histor.dry-run.v1", operation, locators}`, one
   `{locator, roots, sessions}` row per plan-root pattern, in byte order,
   each root counted once, under the first pattern that finds it
   ([§FS-scope-file.4](requirements.md#4-rules) item 1). `--dry-run` with `--publish-witness` is exit 2.
4. An accounting-named session whose transcript cannot be located (its
   accounting names no absolute transcript path and no locator of its harness finds
   one, [§FS-sources.3](requirements.md#3-sessions-in-phase-1)), or whose located transcript holds none of it (its
   bytes are empty or never name its id, [§FS-sources.3](requirements.md#3-sessions-in-phase-1)), is never dropped: it is an `unheld`
   item of the record, `part-of` its root, with an `accounting-transcripts`
   gap, and the result carries a `bytes_missing` finding naming it, so the
   receipt is `null`. The call still exits 0, and a repeat that matches the
   record reports the same finding. A named transcript that cannot be read
   refuses, exit 1. [§DF-unlocated-session-is-reported](docs/decisions/functional/unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate)
   A file beside it that cannot be read, a subagent's transcript among them,
   refuses nothing: the session is held with an `accounting-transcripts` gap
   and the result carries a `bytes_missing` finding naming the file, so the
   receipt is `null`, whether or not the scope held the session before
   ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)). [§DF-unreadable-session-file-is-a-gap](docs/decisions/functional/unreadable-session-file-is-a-gap.md#df-unreadable-session-file-is-a-gap-a-session-file-histor-cannot-read-is-a-gap-of-its-session)
   The exception is a session the scope already holds: a `held` item of an
   earlier record whose objects no erasure withholds. Its transcript that
   cannot be read, that no locator finds any more, as one its harness
   cleaned up, or that holds none of it any more, as one emptied since,
   adds no item and no finding: its newest
   `accounting-transcripts` row stays the held one, and the call keeps
   everything else with its receipt.
   [§DF-held-session-source-may-vanish](docs/decisions/functional/held-session-source-may-vanish.md#df-held-session-source-may-vanish-a-held-sessions-vanished-transcript-blocks-nothing)
   That holds only while the newest such capture still answers for the
   session: never when the transcript it holds is empty or erased; never
   when the session's files are now ambiguous or outside what its start
   record names ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)), as the held bytes cannot say which file is
   the session's now; and, when its file is now empty or another's, only
   when the held bytes name the session's id. Otherwise its `unheld` item
   and finding stand, as for a session the scope never held. A named
   transcript that cannot be read still refuses nothing for a held session,
   so the scope is never stuck; trace grades one held empty
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 6).
   [§DF-held-transcript-is-judged](docs/decisions/functional/held-transcript-is-judged.md#df-held-transcript-is-judged-a-held-capture-answers-for-a-session-only-while-its-bytes-are-the-sessions)
   A session whose transcript is a secrets file ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)) is
   likewise an `unheld` item with an `accounting-transcripts` gap; its
   transcript path is a `secret` omission of the record instead of a finding,
   and a single-target keep of it refuses `custody_refused`, exit 1.
   [§DF-secret-transcript-is-not-taken](docs/decisions/functional/secret-transcript-is-not-taken.md#df-secret-transcript-is-not-taken-a-transcript-that-is-a-secrets-file-is-never-taken)
   A session whose transcript is not a regular file ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)) is
   kept the same way with a `special-file` omission, and its single-target
   keep refuses `custody_refused`, exit 1, naming the path.
   [§DF-special-transcript-is-not-opened](docs/decisions/functional/special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened)
   An invocation record of a kept root that is not a JSON object, as one a
   crash truncated, may name a session histor cannot see: with sessions
   enrolled, the result carries a `bytes_missing` finding naming the root and
   the record, so the receipt is `null`. The record's bytes are held like any
   other, the call still exits 0, and a repeat reports the same finding.
   [§DF-unreadable-invocation-is-reported](docs/decisions/functional/unreadable-invocation-is-reported.md#df-unreadable-invocation-is-reported-an-invocation-record-histor-cannot-read-is-reported-never-skipped)

### 8. Old work

Old work is captured like new work: there is no backfill mode. A keep of an
enrolled surviving root records `observed_at` as now and keeps the source's own
dates, so a late capture never claims continuous custody. Work that survives
nowhere answers `no_record` with the gap `cause_unknown`; a held root no
binding reaches answers `partial` with the gap `work_unknown`
([§FS-trace.9](requirements.md#9-what-the-walk-reads)). [§DF-no-backfill](docs/decisions/functional/no-backfill.md#df-no-backfill-old-work-is-captured-like-new-work)

### 9. The capture record

1. **Identity.** The record's event body ([§FS-records.5](requirements.md#5-event-bodies)) holds in `details`
   the `identity`: the SHA-256 of the canonical observation tuple of
   [§FS-append.3](requirements.md#3-idempotency), which holds no time, and for a git target no bundle bytes.
   A keep whose identity matches an earlier record of the same kind reuses
   that record, when no newer record observes one of its targets
   ([§FS-keep.4](requirements.md#4-one-call-one-record)). Each item row carries its own `identity`, the one a call
   keeping that item alone with no further details would carry, so a call
   that adds no details reuses the newest record of the same kind holding
   every one of its items, under the same condition. [§DF-capture-identity](docs/decisions/functional/capture-identity.md#df-capture-identity-a-capture-is-recognized-by-a-time-free-identity)
2. **Items.** `details.items` has one row per item: its target, status,
   kind and identity, and for a git target its role, review, repository, object format,
   full oid, base and bundle prerequisites.
3. **Layout.** Under its top-level directory, a git target holds
   `<repo-key>/bundle`, absent at zero distance, where the repo-key is its
   repository id with `:` written `-`; a rhei root holds its files at
   root-relative paths, and a Panta member its project's records under
   `.panta/` ([§FS-workspace.1](requirements.md#1-what-a-rhei-root-keeps)); a session holds its transcript as
   `<harness>/<file name>` and the directory beside it under
   `<harness>/<directory name>/` ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)); an archive, whose target is `object:<64hex>`,
   holds the tar under its file name; a pull request holds `pull.json`. The
   second component is what restore places a bundle or a transcript by
   ([§FS-restore.2](requirements.md#2-layout)).
4. **Disposal.** The uncommitted files of a disposal are one item whose target
   is `workspace:` and the percent-encoded canonical boundary path. That target
   is a selector ([§FS-identifiers.1](requirements.md#1-grammar)); the
   revisions it holds are git items beside it ([§FS-workspace.2](requirements.md#2-disposal) item 3).

## FS-link: declare a missing association

`histor link FROM TO --as TYPE [--repo DIR] [--evidence SELECTOR]`

1. TYPE is one of the seven relation types ([§FS-model.4](requirements.md#4-relations)); anything else is
   exit 2.
2. Both endpoints are validated before anything is written: each must be a
   well-formed selector that resolves to exactly one entity, and the two must
   be different entities. A git id must be a full oid or resolve uniquely in
   `--repo`. Without `--repo`, `git:<hex>` names no format, and only 64 digits
   are a full oid whatever the repository's format: 40 digits are a full
   SHA-1 oid or an abbreviated SHA-256 one, so they resolve first among the
   retained ids, as `log` and `trace` resolve them ([§FS-log.1](requirements.md#1-selection)), and only 40
   digits that match none are the SHA-1 oid `git:sha1:<hex>`; several matches
   are `selector_ambiguous`. A link never names a SHA-1 id for a held SHA-256
   commit. [§DF-link-git-without-format](docs/decisions/functional/link-git-without-format.md#df-link-git-without-format-forty-digits-without-a-format-name-a-held-sha-256-commit-before-a-sha-1-oid) An id histor mints resolves only once a record of the scope
   names it, as its work, a relation endpoint or a target, as `show` finds
   it: a rhei root, run or review (a run or review also through its root).
   A work resolves only once the scope has recorded it: a `bind`, `capture`
   or `loss`, a record that retains a policy, names it in its `work` array,
   as `begin` and a keep under it write. A work only a relation names, as a
   commit's trailer or a pull request's block does, or only a `declare`'s or
   an erasure's `work` array, is not recorded, so a declaration never brings
   one into the scope. `begin --work`, a session kept for its work
   ([§FS-keep.2](requirements.md#2-targets) item 2), a block line ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 7) and trace
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 6) read the same rule; `keep --work` of any other target
   records the work it names ([§FS-keep.3](requirements.md#3-roles-and-options) item 5). A forge, session, matter or mail id is its
   producer's own name and resolves as written. An invalid endpoint is exit
   2. [§DF-a-work-is-recorded-by-a-policy](docs/decisions/functional/a-work-is-recorded-by-a-policy.md#df-a-work-is-recorded-by-a-policy-a-work-is-recorded-only-by-a-record-that-retains-a-policy)
   [§DF-link-endpoints](docs/decisions/functional/link-endpoints.md#df-link-endpoints-a-link-joins-two-different-entities-histor-can-name)
3. Link appends one `declare` record holding the assertion with basis
   `declared` and the optional evidence. An identical assertion is `noop`.
4. A declaration is never retroactive producer evidence, and it rewrites no
   history.
5. `--evidence` names a record (`{record, object: null, locator: null}`), an
   object (`{record: null, object, locator: null}`) or any other selector,
   kept as the locator. A record or object must be in the chain.

## FS-trace: walk back from anything to how it was made

`histor trace SELECTOR [--repo DIR|REPO-ID] [--rev GIT-ID] [--code-base REPO]... [--at RECORD] [--models] [--require-complete] [--format text|json|pr]`

### 1. The walk

Trace walks the retained graph, offline, from the selected entity through
every relation of every basis, and reports nodes, relations, coverage, gaps
and candidates. It reads no live source, no network and no scope file.

### 2. Status and exit

1. `status` is `complete`, `partial` or `no_record`.
2. `complete` means every required coverage row is `present` or
   `not_applicable`; a missing required byte or capability makes the answer
   `partial`; anything held about the query is an answer, and only a query
   nothing held matches is `no_record`.
3. Exit 0 for every answer. With `--require-complete`, `partial` is exit 3 and
   `no_record` is exit 4.

### 3. A cut

`--at RECORD` answers from the chain prefix through RECORD, under every
erasure recorded up to `HEAD`: an older cut never resurrects erased bytes.
[§FS-erase.3](requirements.md#3-rules) A RECORD that is no record of the chain is `selector_invalid`, exit 2,
with or without `--scope` ([§FS-identifiers.7](requirements.md#7-ambiguity-and-absence) item 3).

### 4. Text

Sections come in this order: selector, status, coverage, provenance, reviews,
models, artifacts, candidates, gaps. The resolved full oid of an implicit
revision is printed in the selector section, and so is each run of a line
query's blame, as `blame <start>-<end> <revision>`. `--models` expands the
models section; JSON always carries the model rows.

Each row prints on one readable line, in JSON order: the row's name, then
its fields separated by single spaces. Record, object and git ids abbreviate
to 12 hex digits ([§FS-identifiers.3](requirements.md#3-abbreviation)); every other id prints in full. A
string that is not one plain word prints as a JSON string. An array of
strings prints its elements, each in that short form, joined by `,` when
there is at least one and none holds a comma or is not a plain word
(`observed_on refs/heads/main`), otherwise as a JSON array; any other array
prints as its length (`launches 2`). Evidence prints only in JSON, which
stays the byte-stable projection. [§DF-text-string-lists](docs/decisions/functional/text-string-lists.md#df-text-string-lists-trace-text-prints-a-list-of-names-not-its-count)

| Row | Line |
|---|---|
| coverage | `coverage <source> <subject> <state>[ <reason>]` |
| node | `node <kind> <id>[ <attribute> <value>]…`, attributes in key order, `null` and objects left out |
| relation | `relation <from> <type> <to> <basis>` |
| review | `review <review_id> <verdict> <reviewed_oid>[ landed <landed_oid>]` |
| model | `model <role> <model> <harness> <subject>[ requested <model>][ source_unit <unit>][ invocations <n>][ known_micro_usd <n>][ unknown_count <n>][ prompts <list>][ transcripts <list>]`, an empty list left out, `source_unit` only when it is not `invocation` ([§DF-served-models](docs/decisions/functional/served-models.md#df-served-models-a-model-row-names-the-model-that-served-it)) [§DF-session-names-its-tasks](docs/decisions/functional/session-names-its-tasks.md#df-session-names-its-tasks-a-session-names-the-tasks-it-ran-and-a-model-row-its-sessions-in-text) |
| artifact | `artifact <path> <state>[ <kind>][ <object>][ bytes <n>][ dependencies <n>]`, a null kind or object left out, a `path_b64` as `path_b64 <b64>`, the dependencies as their count |
| candidate | `candidate <kind> <id>[ <reason>]` |
| gap | `gap <code> <subject>[ <detail>]` |

### 5. JSON

`histor.trace.v1`, with `projection: "1.0"` in every output:

```json
{"artifacts":[],"candidates":[],"coverage":[],"erasure_head":"record:<E>","gaps":[],
 "head":"record:<H>","models":[],"nodes":[],"projection":"1.0",
 "query":{"id":"histor:v1:<W>","kind":"work","lines":null,"path":null,"repository":null,"revision":null},
 "relations":[],"reviews":[],"schema":"histor.trace.v1","scope":"<scope-id>","status":"partial"}
```

`head` is the cut, `erasure_head` the latest erasure record in force or
`null`, `scope` the answering scope id or `null`, and `query.lines` is
`{blame, end, start}` or `null`. `blame` lists the runs of consecutive lines
blamed to one revision, `{end, revision, start}` in line order, or is `null`
when no resolver answered ([§FS-trace.10](requirements.md#10-resolving-the-query) item 3).

| Collection | Row shape | Sort key |
|---|---|---|
| nodes | `{id, kind, attributes}` | id |
| relations | `{id, from, to, type, basis, evidence}` | (from, type, to, basis, id) |
| coverage | `{subject, profile, source, state, reason, evidence}` | (subject, source) |
| gaps | `{subject, code, detail, evidence}` | (subject, code, detail) |
| models | `{subject, model, harness, role, invocations, source_unit, known_micro_usd, unknown_count, prompts, transcripts, evidence[, requested]}` | (role, model, harness, source_unit, subject) |
| reviews | `{review_id, reviewed_oid, verdict, landed_oid, evidence}` | (review_id, reviewed_oid, evidence.record) |
| artifacts | `{object, kind, path\|path_b64, bytes, state, dependencies}` | (path, kind, object) |
| candidates | `{kind, id, reason, evidence}` | (kind, id) |

Ties break on canonical row bytes, with `null` before any value. Source event
sequences keep their order. A node's `kind` is `work`, `revision`, `pr`,
`issue`, `root`, `run`, `review`, `invocation`, `spawn`, `session`, `matter` or `mail`, and its `id`
is its canonical selector. A review row keeps the reviewed oid apart from the
landed oid; its `review_id` is the review's selector, and its `verdict` is
the retained verdict or `null` when none is retained, which the text line
prints as `null`. A reached record's review row is in the answer when its
reviewed oid is in the component or it has none. A model row's `invocations`
counts its `source_unit`s, and only a row whose `model` is not the one its
invocations requested carries `requested`, that model or `null` when they
named none ([§FS-sources.8](requirements.md#8-served-models)).

An artifact row is one path a reached record names under the walk, by its
tree path ([§FS-keep.4](requirements.md#4-one-call-one-record)): a tree entry, with its kind, object, bytes and
the object's `state` (`present`, `erased`, `corrupt` or `missing`), or a path the
capture names without holding it, with `object`, `kind` and `bytes` null
and `state` the reason: an omission's own reason ([§FS-objects.3](requirements.md#3-omissions)), or
`deleted` for a path a workspace item deleted from its `head`
([§FS-workspace.2](requirements.md#2-disposal) item 1), at the tree path its item's top-level directory
gives it. [§DF-artifact-paths](docs/decisions/functional/artifact-paths.md#df-artifact-paths-an-artifact-row-names-its-path-held-or-not)
The rows of a top-level directory come from the newest reached record that
names a path under it ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 5), so a re-captured item lists what
its newest capture holds; an older capture's rows answer with `--at`.

### 6. Gap codes

`missing_required`, `object_mismatch`, `erased`, `unsupported`,
`review_absent`, `no_target`, `no_landing_observed`, `cause_unknown`,
`work_unknown`, `work_unrecorded`, `claim_unrecognized`,
`commits_undetermined`, `editor_unavailable`,
`retired_plan_unindexed_phase1`, `loss`, `code_unheld` and
`record_rewritten`. A new code is added here before code emits it.

### 7. The PR block

`--format pr` prints one bounded block:

```text
<!-- histor:v1:start -->
Histor-Work: histor:v1:<32hex>
<!-- histor:v1:end -->
```

1. By default it holds only the opaque `Histor-Work:` lines, one per work the
   answer reaches, sorted; a multi-work pull request lists each work, and a
   work lists itself and no work it shares only an entity with, nor a work
   that only rewrote one of its entities ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 1).
2. With `[links] pr_models` or `pr_cost`, it may add at most one line per model
   row and one cost line. These distinguish reviewed from landed revisions,
   and exact recorded cost from a rounded summary.
   A model row's line is `Histor-Model: <role> <model> <harness> <invocations>`,
   then its `source_unit` when it is not `invocation`, then
   `requested <requested>` when the row carries one ([§FS-sources.8](requirements.md#8-served-models)), so a row
   served by the model it requested prints as it always has, a fallback as
   `Histor-Model: implement model-b claude-code 3 requested model-a`, and a
   subagent's other model as
   `Histor-Model: implement model-c claude-code 2 transcript requested model-a`:
   the block names every model that served the work. [§DF-served-models](docs/decisions/functional/served-models.md#df-served-models-a-model-row-names-the-model-that-served-it)
   With `pr_models`, each review row adds `Histor-Reviewed: <reviewed_oid>`,
   followed by `Histor-Landed: <landed_oid>` when the row pairs it with a
   landed revision ([§FS-trace.5](requirements.md#5-json)); then each revision that `lands` in the
   answer and no such line names adds one `Histor-Landed: <revision>` line,
   in selector order, so the block names every revision that lands, whatever
   the merge style: the copies of a rebase merge each, which no review row
   pairs, and the one revision of a squash or a merge commit, which every
   review row pairs as before.
   [§DF-every-landed-revision-is-named](docs/decisions/functional/every-landed-revision-is-named.md#df-every-landed-revision-is-named-the-pr-block-names-every-revision-that-lands)
3. It never includes a private path, a matter title or a transcript snippet.
   With `pr_description = false` the block is empty between its markers.
4. Histor never writes the forge: the caller splices the block into the
   complete body and updates the pull request.

### 8. Projection stability

1. For a given scope, authorization view, resolved full-id query, chain
   prefix, effective erasures, available objects, and projection and resolver
   versions, trace returns the same bytes.
2. The current scope file, wall clock, TTY, live witness state, checkout paths
   and dirty files never enter the answer; a launch's worktree is the one its
   record holds.
3. Line resolution pins `git-blame-v1`:
   `git blame --line-porcelain --root -L S,E REV -- PATH` with Git 2.43.0
   semantics and defaults, replace refs and grafts excluded. No configuration
   enters it: not system or global, not `GIT_CONFIG_PARAMETERS` or
   `GIT_CONFIG_COUNT` from the environment, and not the checkout's own
   (`blame.ignoreRevsFile`, `diff.indentHeuristic`, textconv drivers), so a
   checkout blames as the held revision does. An incompatible resolver
   reports `unsupported`.
   [§DF-blame-defaults](docs/decisions/functional/blame-defaults.md#df-blame-defaults-a-line-is-blamed-with-gits-defaults-whatever-the-checkout-configures)
4. A future byte-changing projection must add `--projection` and keep
   producing `1.0` on request. [§DF-small-surface](docs/decisions/functional/small-surface.md#df-small-surface-the-smallest-option-set-plus-one)

### 9. What the walk reads

1. **The component.** The walk starts from the query's entities and adds both
   endpoints of every relation, of any basis, that touches what it holds,
   until nothing changes, but it never passes through a work into another
   work. The query's works are the works it names and those it reaches
   without passing through a work; from them the walk goes on to every
   entity they relate, and a relation whose other endpoint is any other
   work is not followed and is not in the answer. So an entity part-of
   several works joins those works when the query reaches it first, and
   leaves the others out when the query reaches it through one of its works:
   pull request #7 `part-of` W1 and W2 and #8 `part-of` W2 and W3 never put
   W1 into W3's answer. A pull request's commits are `part-of` it
   ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 6), so the works of a query of the pull request
   include every work one of its commits is `part-of`. That relation enters
   the pull request only from the pull request's side, as `rewrites` enters
   its work only from the work's: a query that reaches a commit before the
   pull request never goes on through it to a pull request that carries it,
   so a commit's answer names its own works, not every work of its pull
   request, and stacked pull requests sharing a commit never join each
   other's works. [§DF-pr-commit-is-entered-from-the-pr](docs/decisions/functional/pr-commit-is-entered-from-the-pr.md#df-pr-commit-is-entered-from-the-pr-a-pull-request-reaches-its-commits-and-a-commit-never-reaches-the-pull-requests-that-carry-it)
   A join a pull request's block makes ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 5) is entered
   the same way, only from the pull request's side: a query that reaches a
   work never goes on through it to a pull request whose block names the
   work. A work's own pull requests are those a keep's `--work` or a `link`
   declared part of it. So the block an upper stacked pull request splices,
   which names the lower one's work through the commit they share, never
   puts the upper one, its head, reviews or landings into the lower one's
   answer or into that work's. [§DF-a-block-join-is-entered-from-the-pr](docs/decisions/functional/a-block-join-is-entered-from-the-pr.md#df-a-block-join-is-entered-from-the-pr-a-work-never-reaches-a-pull-request-through-that-pull-requests-block)
   The walk reads a pull
   request's observed joins and commits from its newest observation only,
   and a block line nothing else ties to the pull request joins nothing
   ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 7). A record's `work` array joins nothing by itself:
   one keep record may hold many works ([§FS-keep.4](requirements.md#4-one-call-one-record)).
   A `rewrites` relation enters its work only from the work's side: a work
   that rewrote an entity the query reaches before any work is a node of the
   answer with that relation, but not one of the query's works, so the walk
   goes on from it to nothing, it reaches no record, and the work grading
   (item 7) and the PR block ([§FS-trace.7](requirements.md#7-the-pr-block)) do not count it.
   [§DF-rewriter-is-not-a-producer](docs/decisions/functional/rewriter-is-not-a-producer.md#df-rewriter-is-not-a-producer-a-work-that-rewrote-an-entity-is-not-its-work)
   [§DF-works-are-not-crossed](docs/decisions/functional/works-are-not-crossed.md#df-works-are-not-crossed-the-walk-never-passes-through-a-work-into-another-work)
2. **Reached records.** A record of the cut is reached when a relation of its
   body touches the component, its `work` array names a work in it, a
   top-level directory of its tree names an entity in it (a node, or an
   object: a native archive is held under `object:<sha256>/`), it has a held
   item (a `details.items` row in status `held` or `held_dependent`) whose
   target is in it, as a commit held at zero distance is, with no tree entry
   ([§FS-keep.9](requirements.md#9-the-capture-record) item 3) and its oid a prerequisite ([§FS-restore.5](requirements.md#5-missing-bytes)),
   [§DF-zero-distance-is-reached](docs/decisions/functional/zero-distance-is-reached.md#df-zero-distance-is-reached-a-commit-held-at-zero-distance-is-reached-through-its-item)
   it is a `loss` record with a lost item (a `details.items` row in status `loss`) whose
   target is in it, or it has an unheld item (a `details.items` row in status
   `unheld`) whose target is in it: a durable unheld observation, such as the
   one `warn` records for a pushed-over head whose objects are missing
   ([§FS-hook.2](requirements.md#2-pre-push) item 3), answers for the target it could not hold.
   [§DF-unheld-is-reached](docs/decisions/functional/unheld-is-reached.md#df-unheld-is-reached-an-unheld-observation-is-reached-through-its-target)
   A record is also reached when a held item's `carries` ([§FS-revisions.4](requirements.md#4-bundles)
   item 5) names a seed of the walk, a git id the query names or a blamed
   revision: the bundle holds that commit's bytes. Carrying relates the
   commit to nothing, so it is matched against the seeds only and never
   spreads through the component. [§DF-bundle-carries](docs/decisions/functional/bundle-carries.md#df-bundle-carries-a-bundle-holds-every-commit-it-carries)
   A record a record or object query starts from is reached the same way,
   matched against the seeds only ([§FS-trace.10](requirements.md#10-resolving-the-query) item 4).
   Every revision of the component also reaches the oldest record of the
   cut that holds it, under a top-level directory of its tree or in a held
   item's `carries`, and no later record by that holding: a landed commit
   that a keep of the base branch carries below its tip is held by that keep.
   [§DF-oldest-holder](docs/decisions/functional/oldest-holder.md#df-oldest-holder-a-revision-the-walk-reaches-is-held-by-the-oldest-record-that-holds-it)
3. **Bodies.** From each reached body the walk reads `relations`, the
   `coverage` rows, and in `details`: `attributes` (`{<selector>: {...}}`,
   merged oldest first; `observed_on` lists accumulate), `models`, `reviews`, `candidates`, `retired`
   (the roots an ephor ledger entry retired), a `loss` record's `items`
   and `reason`, and a held session item's `served` rows, the newest reached
   capture of each session replacing an older one's ([§FS-sources.8](requirements.md#8-served-models)). A reached `bind` record is one launch: it adds
   `{record, repository, root, worktree}`, from its record id and its
   details, to the `launches` attribute of its work's node, in chain order,
   so a work begun twice shows two launches ([§FS-begin.1](requirements.md#1-the-binding-environment)). Coverage
   rows are read oldest first like `attributes`: the rows of a newer reached
   record for a `(subject, source)` replace an older record's, so the newest
   observation is the one the answer shows and grades. [§DF-newest-coverage](docs/decisions/functional/newest-coverage.md#df-newest-coverage-the-newest-observation-is-the-coverage) A row that names a `subject`
   outside the component is left out, as is a tree entry whose top-level
   directory names an entity outside it, unless that entity's item carries a
   seed or a revision whose oldest holder the record is (item 2). A row without `evidence` gets
   `{record, object, locator}` naming its record and body.
4. **Relation ids.** A relation's id is the SHA-256, in 64 hex digits, of the
   canonical `{basis, evidence, from, to, type}` its body holds. The same
   assertion from several records is one row, with the oldest evidence.
5. **Artifacts.** Every tree entry with an object is an artifact whose state is
   `present`, `erased`, `corrupt` (held bytes that do not hash to the id) or
   `missing`; a bundle's dependencies are its prerequisite oids. Artifacts
   are read oldest first like coverage, per top-level directory of the tree
   (the item a capture holds): the paths a newer reached record names under
   that directory, held or not, replace an older record's, so a changed file
   lists once and a file the newer capture no longer holds is not listed.
   [§DF-newest-capture](docs/decisions/functional/newest-capture.md#df-newest-capture-the-newest-capture-is-the-artifacts)
6. **Requirements.** Each work's requirements are the `scope.coverage.require`
   list of the `histor.policy.v1` object retained by the newest reached record
   that names the work and has a policy; the object nests the scope file's
   tables under `scope` ([§FS-scope-file.1](requirements.md#1-location-and-effect)). A required source is graded per subject: each
   subject a row of that source names is covered only by a row of that
   source for that subject in state `present` or `not_applicable`, so one
   subject's row never covers another's, and an uncovered subject is a gap in
   the state its rows record. A required source that no row of the work
   names adds a coverage row in state `gap` with the work as subject. A row
   is the work's when its subject is the work or one of its parts: an entity
   `part-of` the work, or `part-of` one of its parts, through no other work,
   as a root a begin bound, its runs and sessions, a commit a trailer joins,
   and a pull request with its commits; a head is the work's on the same
   terms, and a pull request's head is a head of each work the pull request
   is `part-of`. So in an answer with several works no work's rows stand in
   for another's: a work with no root, run or session of its own is a
   `missing_required` gap of its own, whatever its siblings hold. Nor does
   a work's policy grade a sibling's subjects: a subject that is the work,
   a part or a head of some work the answer grades is graded under the
   policies of those works alone, so its rows and gaps cite one of them as
   evidence, and only a subject no graded work owns is graded under each
   work's policy. A work no reached `bind`, `capture` or `loss` names in its
   `work` array, as one only a commit's trailer, a block or a declaration
   names ([§FS-link](requirements.md#fs-link-declare-a-missing-association) item 2), has no retained policy: it adds a `work_unrecorded` gap with the work as
   subject, since nothing this scope bound says what it requires. A work
   whose newest such record's policy cannot be read adds a `missing_required`
   gap with the work as subject. No work of the answer goes ungraded.
   [§DF-a-work-is-recorded-by-a-policy](docs/decisions/functional/a-work-is-recorded-by-a-policy.md#df-a-work-is-recorded-by-a-policy-a-work-is-recorded-only-by-a-record-that-retains-a-policy)
   [§DF-each-work-is-graded-on-its-own](docs/decisions/functional/each-work-is-graded-on-its-own.md#df-each-work-is-graded-on-its-own-each-work-of-an-answer-is-graded-on-its-own-rows)
   [§DF-coverage-per-subject](docs/decisions/functional/coverage-per-subject.md#df-coverage-per-subject-coverage-is-graded-per-subject)
   `accounting-transcripts` also grades every session the accounting names:
   each session an `invocation` model row of the answer lists in its
   `transcripts` ([§FS-sources.1](requirements.md#1-what-each-source-can-establish)) that no row of that source names, because no
   reached capture holds or reports it, as when its single-target keep
   refused or only its root was kept, adds a coverage row in state `gap`,
   reason `no retained capture holds its transcript`, with the session as
   subject and the model row's evidence. So the answer grades a session
   whichever keeps ran, and a held sibling session never stands in for it.
   [§DF-named-session-is-graded](docs/decisions/functional/named-session-is-graded.md#df-named-session-is-graded-a-session-an-invocation-record-names-is-graded-whether-or-not-a-capture-holds-it)
   A session whose newest reached capture holds its transcript, the
   `transcript` entry at `<harness>/<file name>`, as no bytes has each
   `present` row of that source graded `gap`, reason `its transcript is
   empty`, whatever the capture said, as a histor that held any located
   file, or a transcript cut between the check and the hold, left one.
   [§DF-held-transcript-is-judged](docs/decisions/functional/held-transcript-is-judged.md#df-held-transcript-is-judged-a-held-capture-answers-for-a-session-only-while-its-bytes-are-the-sessions) `reviewed-code`
   also grades every head: each subject of a `produced-code` row that no
   `superseded-code` row names. A head no `reviewed-code` row names adds a
   coverage row in state `gap` with the head as subject, so approval of a
   predecessor never covers it ([§FS-revisions.1](requirements.md#1-roles) item 2).
   [§DF-heads-need-review](docs/decisions/functional/heads-need-review.md#df-heads-need-review-every-produced-head-is-graded-on-its-own-review)
   A pull request's `head_oid`, its newest observation's, is a head too, of
   every work the pull request is `part-of`, whether or not any capture holds
   it as produced: a head the forge reports that no keep bound to the work,
   as one an unhooked commit or the forge's "Update branch" made, is
   `review_absent` until its review is recorded, never left out of a
   `complete` answer. No `superseded-code` row leaves it out, whenever it
   was recorded: a keep that declares the head rewritten says what the
   branch holds, not what the forge ships, so the head stays graded until
   an observation of the pull request names another one, and a merged pull
   request's head stays graded for good. Only a pull request whose newest
   observation's `state` is `closed`, one closed without merging, ships
   nothing, and its head is not graded.
   [§DF-pr-head-is-a-head](docs/decisions/functional/pr-head-is-a-head.md#df-pr-head-is-a-head-a-pull-requests-head-is-a-head-of-every-work-it-is-part-of)
   A revision that `lands` a pull request
   is also covered by a `reviewed-code` row for that pull request's
   `head_oid`: a rebase or squash copy is graded through the head it merged
   from, so a reconcile that holds the copy never makes the answer worse.
   [§DF-landed-copy-is-graded-through-its-head](docs/decisions/functional/landed-copy-is-graded-through-its-head.md#df-landed-copy-is-graded-through-its-head-a-landed-copy-is-graded-on-the-review-of-the-head-it-merged-from)
   A revision `part-of` a pull request is covered the same way by a
   `reviewed-code` row for that pull request's `head_oid`: the review of the
   head saw every commit of the pull request ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 6).
   [§DF-pr-commits-are-part-of-it](docs/decisions/functional/pr-commits-are-part-of-it.md#df-pr-commits-are-part-of-it-a-pull-requests-commits-are-part-of-it-so-its-answer-names-every-work-behind-them) A revision that
   `lands` a work is also covered once that work has a head `part-of` it
   other than the revisions that land it and `reviewed-code` rows cover
   every such head: a copy `link … --as lands` declares with no forge is
   graded through the heads it copies, so a keep that holds it never makes
   the answer worse, while one unreviewed head of the work leaves it
   uncovered.
   [§DF-work-landing-is-graded-through-its-heads](docs/decisions/functional/work-landing-is-graded-through-its-heads.md#df-work-landing-is-graded-through-its-heads-a-copy-that-lands-a-work-is-graded-on-the-reviews-of-that-works-heads) A revision a held
   item's `carries` lists ([§FS-revisions.4](requirements.md#4-bundles) item 5) is also covered by a
   `reviewed-code` row for that item's target: an intermediate commit of a
   branch is graded through the head whose bundle carries it, so a reconcile
   that holds it never makes the answer worse, while a descendant is never
   covered by the review of a commit it carries.
   [§DF-carried-commit-is-graded-through-its-head](docs/decisions/functional/carried-commit-is-graded-through-its-head.md#df-carried-commit-is-graded-through-its-head-a-commit-a-held-bundle-carries-is-graded-on-the-review-of-that-bundles-target) A policy whose
   `scope.sources` enrolls no producer source (`rhei` not true and `agents`
   empty) also requires `producer-sources`, which nothing covers: its row is
   in state `not_enrolled`.
7. **Gaps.** `missing_required`: a reached record's object is missing or a
   required source is uncovered; `object_mismatch`: such an object is
   corrupt, with detail `the bytes do not hash to the id`, the finding keep,
   show and verify name it by; `erased`: such an object is erased;
   `unsupported`: a required source is unsupported, or no resolver can answer
   a line query; `review_absent`: `reviewed-code` is uncovered; `no_target`: a
   review row has no reviewed oid; `no_landing_observed`: a pull request
   whose attributes say `merged` has no `lands` relation, or has one but a
   `merge_style` that is not a string, so the landing of its commits other
   than the merge commit is undetermined ([§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles) item 1), or one whose state
   is `closed` when no `lands` relation reaches a pull request `part-of` a
   work it is `part-of` (abandoned work, [§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles));
   `editor_unavailable`: a revision a line query resolved to has no recorded
   or observed `authored` relation ([§FS-coverage.5](requirements.md#5-line-editors));
   `retired_plan_unindexed_phase1`: a retired root has no later capture
   ([§FS-workspace.5](requirements.md#5-retirement)); `loss`: a reached `loss` record lost an item whose
   target is in the component, or whose `work` array names a work in it, with
   that target as subject, the recorded reason as detail and the record as
   evidence ([§FS-workspace.3](requirements.md#3-loss)); `cause_unknown`: the answer reaches no retained record;
   `work_unknown`: the answer reaches a retained record, such as a held root,
   archive, revision or session or an unheld observation, but no work (a
   work that only rewrote what it reaches is not one, item 1), with
   the query as subject; its detail calls those records reached, not held,
   since an unheld observation holds nothing. A line query that blamed grades each blamed revision
   instead, by the walk from that revision alone and with the revision as
   subject, so a range names the lines that reach no work and gives them the
   row the lines alone would give.
   [§DF-line-blame-runs](docs/decisions/functional/line-blame-runs.md#df-line-blame-runs-a-line-answer-maps-each-run-of-lines-to-its-revision)
   `work_unrecorded`: a work of the answer that no reached `bind`, `capture`
   or `loss` names in its `work` array (item 6), with the work as subject;
   `claim_unrecognized`: a pull request of the component whose newest
   observation's block names a work it does not join ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests)
   item 7), with the pull request as subject, the record as evidence and a
   detail naming the work and why;
   `commits_undetermined`: a pull request of the component whose newest
   observation could not list its commits ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) items 6-7), with
   the pull request as subject, the record as evidence and the observation's
   detail.
   `code_unheld`: in a recovery tree's manifest only, a code id `BUILD.json`
   lists that no reached record holds and no `repo/` contains ([§FS-restore.5](requirements.md#5-missing-bytes)).
8. **Status.** `no_record` when the answer reaches no retained record,
   whatever facts it lists; otherwise `partial` when any gap exists, else
   `complete`. A held entity that reaches no work is therefore `partial`,
   never `no_record`. [§DF-held-is-an-answer](docs/decisions/functional/held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer)
   An unqualified query that reached no record answers with `scope`, `head`
   and `erasure_head` all `null`. [§FS-identifiers.7](requirements.md#7-ambiguity-and-absence)

### 10. Resolving the query

1. A git id resolves within the retained revisions, the commits a held
   bundle carries among them ([§FS-revisions.4](requirements.md#4-bundles) item 5), or with a readable
   `--repo` checkout through `git rev-parse`; the query names the full oid
   of the object named, an annotated tag unpeeled ([§FS-revisions.4](requirements.md#4-bundles) item 4).
   The current directory never resolves a git id, so the same selector
   answers alike from any directory; only a line query reads it (item 3).
2. A forge id without a host, and `pr:#N`, resolve among the retained forge
   ids; several matches are `selector_ambiguous` with the candidates.
3. A line query blames in a readable checkout, `--repo DIR` or the current
   directory, at `--rev` or the checkout's `HEAD`; its seeds are the blamed
   revisions, and `query.lines.blame` names the revision of each run of lines
   ([§FS-trace.5](requirements.md#5-json)). A path missing at the revision is `path_missing` and a range
   beyond the file is `selector_invalid`, both exit 2. When no `--rev` is
   given and the checkout's file at the path differs from it at `HEAD`,
   staged or not, the answer is still `HEAD`'s lines, since dirty files never
   enter it ([§FS-trace.8](requirements.md#8-projection-stability) item 2), and stderr carries one line,
   `histor: note: <path> differs in the checkout from <revision>; the lines are that revision's`.
   [§DF-dirty-line-note](docs/decisions/functional/dirty-line-note.md#df-dirty-line-note-a-line-blamed-at-head-says-when-the-checkouts-file-differs)
   A logical repository id
   never invents a `HEAD`: with `--rev` it blames the held revision instead.
   Without a readable checkout, a line query missing either the logical
   repository or `--rev` is refused ([§FS-identifiers.5](requirements.md#5-repository-context) item 3).
   Every bundle of that repository the cut holds is unbundled into a scratch
   repository under the vault's `tmp/`, after the prerequisites of a thin
   bundle and the custodian bases of the held items are fetched from the
   `--code-base` repositories that have them; trace blames there and removes
   the scratch repository, and nothing else is written. A revision that does
   not materialize is the resolver row `unsupported`, never `selector_invalid`.
   `--code-base` is read for nothing else. When the resolver row is
   `unsupported`, the query seeds the revision it resolves at instead of
   blamed revisions, so a held revision is still an answer, `partial` and
   never `no_record` ([§FS-trace.2](requirements.md#2-status-and-exit) item 2).
   [§DF-held-blame](docs/decisions/functional/held-blame.md#df-held-blame-a-line-query-by-logical-repository-blames-the-held-revision)
   `query.repository` is the logical repository id `--repo` names, by id or
   alias, else `null`: a checkout resolves the revision and the blame but never names a
   repository, so the answer is the same from the vault, from its scope image
   and after the scope file's paths change ([§FS-trace.8](requirements.md#8-projection-stability) item 2).
4. A record query starts from that record and the entities it names; an
   object query from the object, every record that names it and their
   entities. A record the query starts from is reached even when it names no
   entity, as when its tree is erased: the answer is `partial` with the gap
   `erased` ([§FS-erase.3](requirements.md#3-rules) item 1), never `no_record`.
   [§DF-queried-record-is-reached](docs/decisions/functional/queried-record-is-reached.md#df-queried-record-is-reached-a-record-the-query-names-is-reached)
5. A `mail:` query answers `no_record` with the coverage `not_enrolled` while
   akoe is not enrolled. [§FS-sources.7](requirements.md#7-mail)

## FS-log: the records, newest first

`histor log [SELECTOR] [--at RECORD] [--limit N]`

### 1. Selection

Log lists records newest first, from `HEAD` or the `--at` cut. With a
selector, it lists the records whose `work` array, tree, held items or
relations mention that entity: a tree mentions it when one of its top-level directories names
it ([§FS-keep.4](requirements.md#4-one-call-one-record)), so a keep without
`--work` is listed by its targets. A held item (a `details.items` row in
status `held` or `held_dependent`) mentions its target, so a commit held at
zero distance, which has no tree entry, lists its record too
([§DF-zero-distance-is-reached](docs/decisions/functional/zero-distance-is-reached.md#df-zero-distance-is-reached-a-commit-held-at-zero-distance-is-reached-through-its-item)). An erase record mentions every object its
erasure header names ([§FS-records.6](requirements.md#6-erasure-header)), so
`log object:<id>` shows when and why that object was erased
([§DF-erasure-audit](docs/decisions/functional/erasure-audit.md#df-erasure-audit-an-objects-log-shows-its-erasure)).
The selector resolves as trace resolves it: an abbreviated `git` id and
`git:<hex>` without a format among the retained revisions, a forge id without
a host and `pr:#N` among the retained forge ids
([§FS-identifiers.3](requirements.md#3-abbreviation), [§FS-identifiers.4](requirements.md#4-forge-ids), [§FS-trace.10](requirements.md#10-resolving-the-query) items 1-2), so
every spelling lists the records its full id lists; several matches are
`selector_ambiguous`, exit 2.
`--limit` defaults to 50, and 0 means all. An empty list is exit 0.

### 2. Output

Text prints one line per record: its id, `seq`, `kind` and its works, or `-`.
JSON is `{schema: "histor.log.v1", scope, head, records}`, with one row
`{record, seq, kind, work, parent}` per record in log order.

## FS-show: one record, object or entity

`histor show SELECTOR [--at RECORD] [--raw]`

1. A record prints its fields as text; with `--json` it prints the record
   file's exact bytes.
2. An object prints its id, size, kind and state; a structured object with
   `--json` prints its exact canonical bytes.
3. `--raw` emits exactly the permitted object bytes, and is exit 2 together
   with JSON.
4. An entity prints its node and the relations that touch it, as trace rows:
   the node row and the relation rows with the entity as `from` or `to`,
   exactly as its trace at the same cut computes them ([§FS-trace.5](requirements.md#5-json)). Text
   prints them as trace text does; JSON is `{"node", "relations"}` in
   canonical form. An entity no record of the cut names is `bytes_missing`,
   exit 1; a line or a workspace names no node and is `selector_invalid`,
   pointing to trace (and restore, for a workspace), and an entity has no
   bytes for `--raw`, both exit 2.
5. Show refuses erased, missing or corrupt bytes, exit 1.

## FS-restore: export a recovery tree

### 1. Forms

1. `histor restore SELECTOR --to NEW-DIR [--at RECORD] [--code-base REPO]... [--allow-partial]`
   exports the recovery tree of the selected entity.
2. `histor restore --scope-image --to NEW-DIR [--at RECORD]` writes a
   same-owner copy of the vault ([§FS-restore.6](requirements.md#6-scope-images)).
3. **Anything held is an answer.** The recovery tree holds the bytes of every
   record the walk reaches ([§FS-trace.9](requirements.md#9-what-the-walk-reads)), whether or not it reaches a
   work: a held revision, root or receipt record without a work exports its
   bytes, and a commit a held bundle carries exports that bundle. A missing
   work never refuses: restore refuses with `bytes_missing`, exit 1, when the
   walk reaches no record, and otherwise only over missing bytes
   ([§FS-restore.5](requirements.md#5-missing-bytes)). [§DF-restore-held-bytes](docs/decisions/functional/restore-held-bytes.md#df-restore-held-bytes-restore-exports-what-is-held-with-or-without-a-work)

### 2. Layout

```text
recovered/
  manifest.json                            every file → source identity, run, harness, original path
  BUILD.json                               build and source ids, CLI versions, adapters, models, code ids
  workspace/observations/<record64>/...    each observation, never blended
  workspace/latest/...                     only when one coherent latest exists
  archives/<sha256>.tar                    native archives, exact bytes
  prompts/<sha256>.md                      recorded prompts
  configs/<sha256>.json                    recorded configs
  transcripts/<harness>/<sha256>           permitted session bytes
  bundles/<repo-key>/<sha256>.bundle       code bundles, with their metadata in the manifest
  forge/<sha256>.json                      forge observations, such as a pull request's pull.json
  repo/<repo-key>/                         the materialized repository, after verified prerequisites
```

1. Every exported file under `archives/`, `prompts/`, `configs/`,
   `transcripts/`, `bundles/` and `forge/` is named by the SHA-256 of its bytes with the
   native format's extension, so `sha256sum` checks it against its own name.
   [§DF-hash-named-restore](docs/decisions/functional/hash-named-restore.md#df-hash-named-restore-restored-files-are-named-by-their-own-hashes)
2. **Observations and the latest.** `workspace/observations/<record64>/`
   holds the observation's tree as recorded, each target under its encoded
   top-level directory ([§FS-keep.4](requirements.md#4-one-call-one-record)), or, when that name is too long for a
   file name, under the fallback name of item 7. `workspace/latest/` lays out the newest
   observation as it stood: a root's files at the top, and for a disposal its
   uncommitted files at the top with each root it contains at that root's
   path under the boundary ([§FS-keep.9](requirements.md#9-the-capture-record) item 4). It is omitted, with the reason in
   the manifest, when the latest is ambiguous across roots: the observations
   reached span more than one root, a disposal and the roots it contains
   counting as one, also where such a root was observed in a record of its
   own. A disposal observes its boundary even when it holds no file of its
   own, as for a worktree whose every change was committed: its observation
   directory is written, empty when it holds nothing, so each `workspaces`
   row (item 5) names a directory of the recovery tree, and as the newest
   observation it lays out `workspace/latest/`, an empty directory beside the
   roots it contains, rather than omitting it.
   [§DF-disposal-latest](docs/decisions/functional/disposal-latest.md#df-disposal-latest-a-disposal-restores-as-the-worktree-it-was)
   A disposal's uncommitted files and deleted paths apply to its `head`'s
   tree at its `prefix` ([§FS-workspace.2](requirements.md#2-disposal) item 3): the manifest's `workspaces` rows
   name that commit and prefix for the disposal's observation directory and,
   when it lays out the latest, for `workspace/latest`, so the boundary is that
   commit's tree at the prefix minus the `deleted` rows plus the exported
   files.
   [§DF-restore-workspace-base](docs/decisions/functional/restore-workspace-base.md#df-restore-workspace-base-a-restored-disposal-names-the-commit-its-files-apply-to)
3. `BUILD.json` records the known instruction-file observations, never a whole
   home directory. [§FS-sources.5](requirements.md#5-prompts)

4. **Placement.** A tree entry's kind places it: `archive` under `archives/`,
   `prompt` under `prompts/`, `config` under `configs/`, `transcript` under
   `transcripts/<harness>/`, `bundle` under `bundles/<repo-key>/` and
   `forge` under `forge/` as `.json`, where
   the harness and the repo-key are the entry's second path component (the
   first is its target). `file`, `symlink` and `directory` entries are
   workspace observations. Every kind of [§FS-objects.2](requirements.md#2-trees) item 4 has
   a place, so no held entry is dropped without a file or an omitted row.
   [§DF-restore-forge](docs/decisions/functional/restore-forge.md#df-restore-forge-a-held-forge-observation-restores-under-forge) An absolute or escaping symlink target is unsafe:
   escaping means it resolves outside the root the entry was captured under,
   resolved as the kernel would through the links held in the same capture,
   a contained root's at its place in `workspace/latest/`, the last
   component's too. A resolution that leaves that root at any step, meets an
   empty or absolute link, or follows more than 40 links is unsafe.
   [§DF-restore-unsafe-symlinks](docs/decisions/functional/restore-unsafe-symlinks.md#df-restore-unsafe-symlinks-restore-omits-an-unsafe-symlink-and-continues)
5. **Manifest.** `manifest.json` is canonical `histor.restore.v1`
   `{schema, scope, head, query, files, omitted, gaps, repositories,
   workspaces}`: one
   file row `{path|path_b64, object, bytes, kind, mode, record, source, run,
   harness, original_path}` per exported file, its recovery-tree path in
   `path_b64` when that path is not valid UTF-8 ([§FS-objects.2](requirements.md#2-trees))
   [§DF-restore-path-b64](docs/decisions/functional/restore-path-b64.md#df-restore-path-b64-a-restored-file-keeps-its-own-row-whatever-its-name),
   `mode` being the entry's tree mode,
   `run` the run the evidence ties the file to: the `run` its capture item
   records (an archive kept with `--run`), else the run its item's target is
   `part-of` in the record's relations (a session its accounting names under
   a run), else null, as for a root's own files, a workspace observation and
   a bundle
   [§DF-restore-run-from-evidence](docs/decisions/functional/restore-run-from-evidence.md#df-restore-run-from-evidence-a-restored-file-names-only-the-run-its-evidence-ties-it-to),
   the omitted parts with their reasons (each capture's own omissions
   ([§FS-objects.3](requirements.md#3-omissions)) at their recovery-tree paths, under the observation
   and, when written, under `workspace/latest/` for the targets it lays out,
   the root, the disposal and each root it contains, so the omission of a
   session kept in the same record, which the latest does not lay out, is
   listed under the observation alone; an unsafe symlink as
   `{path|path_b64, reason: "unsafe_symlink", link|link_b64}`, its
   recovery-tree path and its link text; a path a workspace observation
   deleted from its `head` with reason `deleted` where it would have been
   exported, [§FS-workspace.2](requirements.md#2-disposal) item 1),
   the gap rows of [§FS-trace.5](requirements.md#5-json), per repo-key its bundles, prerequisites
   and whether `repo/` was materialized, and per reached disposal one
   `workspaces` row `{path, record, target, repo_key, head, prefix|prefix_b64}`: its observation
   directory `workspace/observations/<record64>/<name>`, `<name>` being its
   encoded top-level directory or its fallback name (item 7), a second row with path
   `workspace/latest` when the latest is laid out from it, the disposal's
   record, its `workspace:` target, which holds its boundary path whole
   whatever name its directory has, its repository's repo-key and its workspace item's `head` and
   `prefix` (each `null` outside git, `head` also on an unborn branch),
   whether or not `repo/` holds that commit.
6. **BUILD.json** is canonical `histor.build.v1` `{schema, histor, scope,
   head, sources, adapters, models, code, instruction_files}`.
7. **Long names.** An observation's directory under
   `workspace/observations/<record64>/` takes its target's encoded top-level
   directory as its name when that name is at most 255 bytes, so a short path
   keeps that name byte for byte. A longer one cannot be a file name: each
   `/` of a boundary path takes 5 bytes there (`%252F`), so a disposal of a
   worktree at a deep path passes 255 bytes. Only then the directory takes
   the fallback name: the first 221 bytes of the encoded name, cut back so
   they end on a whole character and outside any `%25` or `%2F` escape,
   then `%~`, then the first 32 lowercase hex digits of the
   SHA-256 of the target, the selector the record's item names (for a
   disposal `workspace:` and its percent-encoded boundary path). At most
   221 + 2 + 32 = 255 bytes, it always fits.
   1. The limit is the constant 255, `NAME_MAX` on Linux and macOS, never what
      the destination's file system reports: the name is a function of the
      target alone, with no time, destination or counter in it, so restoring
      the same disposal twice, to any destination, gives the same name.
   2. Two different targets never share a directory name. Their encoded
      names differ, since the encoding is one-to-one; two fallback names
      differ unless the first 128 bits of the SHA-256 of two different
      selectors agree, which no one can bring about even for paths chosen to
      collide (a birthday bound of 2^64 digests); and a fallback name is never
      an encoded name, since every `%` of an encoded name begins `%25` or
      `%2F`, so no target decodes from it.
   3. The full target stays recorded where restore records provenance: in the
      disposal's `workspaces` rows (item 5) and in the `original_path` of
      every file row exported under the directory, which is the tree path,
      encoded top-level directory first. Every path under the directory, its
      files, omitted and `deleted` rows included, uses the fallback name;
      `workspace/latest/` names no top-level directory and is unchanged.
   [§DF-restore-long-names](docs/decisions/functional/restore-long-names.md#df-restore-long-names-a-name-too-long-for-a-file-falls-back-to-a-cut-and-a-hash)

### 3. Publication

Restore stages into a sibling directory of NEW-DIR and publishes with a
no-replace rename. It holds an exclusive lock on that staging directory from
creating it until it publishes or discards it, and before it stages it removes
every staging sibling of the same NEW-DIR whose lock it can take, since no
restore still holds one; a killed restore's recovered bytes do not outlive the
next restore to that destination.
[§DF-restore-staging-reclaimed](docs/decisions/functional/restore-staging-reclaimed.md#df-restore-staging-reclaimed-a-dead-restores-staging-is-reclaimed-by-the-next-restore)
It refuses, exit 2, a destination that exists or appears
meanwhile; it refuses, exit 1, collisions and a name it cannot write: a path
component of more than 255 bytes below an observation's directory, a file
name the capture held as it found it. An observation's directory itself,
a name histor composes, always fits, under
its fallback name when its encoded name does not
([§FS-restore.2](requirements.md#2-layout) item 7), so a disposal at any depth restores, with or
without `--allow-partial`.
[§DF-restore-long-names](docs/decisions/functional/restore-long-names.md#df-restore-long-names-a-name-too-long-for-a-file-falls-back-to-a-cut-and-a-hash) It
never refuses over an unsafe symlink: it writes no link, records the omission
in `manifest.json` ([§FS-restore.2](requirements.md#2-layout) item 5) and
continues, with or without `--allow-partial`.
[§DF-restore-unsafe-symlinks](docs/decisions/functional/restore-unsafe-symlinks.md#df-restore-unsafe-symlinks-restore-omits-an-unsafe-symlink-and-continues)
It writes a file as git checks one out, `0666`, or `0777` for `"100755"`,
under the caller's umask, and a `directory` entry as an empty directory.
[§DF-git-modes](docs/decisions/functional/git-modes.md#df-git-modes-file-modes-follow-git-and-an-empty-directory-is-an-entry)
No lock, PID, socket, ownership or budget journal is restored as
live authority.

### 4. Three levels

| Level | Promise |
|---|---|
| 1. Recorded bytes | Exact, permitted, retained bytes, subject to declared code dependencies. This is phase 1's guarantee. |
| 2. Rerender | Composing the original prompt again. Not a general guarantee; a later rhei renderer consuming a retained pre-spawn envelope is the route. |
| 3. Re-execute | Additionally needs toolchains, services, credentials and admission. Equal model output is not guaranteed. |

### 5. Missing bytes

A missing required object or bundle base refuses with `bytes_missing`, exit 1,
and publishes nothing; a corrupt one refuses the same way with
`object_mismatch`, so corruption is never reported as a deleted file.
[§DF-corrupt-is-not-missing](docs/decisions/functional/corrupt-is-not-missing.md#df-corrupt-is-not-missing-a-corrupt-object-is-named-as-corruption)
The required objects are those trace grades ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 7): each reached
record's own policy, tree and body, and the bytes of every entry of its tree
the answer admits, so an erased tree is the gap `erased`, never an empty
export. One that is missing, corrupt or erased has the same gap row in
`manifest.json` as in trace and an `object_missing`, `object_mismatch` or
`erased` finding in the result, whether or not its record's tree still lays
files out; a corrupt one's finding is `object_mismatch`, like its gap.
[§DF-queried-record-is-reached](docs/decisions/functional/queried-record-is-reached.md#df-queried-record-is-reached-a-record-the-query-names-is-reached) `--code-base REPO` supplies a custodian's repository for bundle
prerequisites. `--allow-partial` exports what is available plus a gap list in
`manifest.json`, never an empty substitute, and exits 0. A commit held at zero
distance has no bundle ([§FS-revisions.5](requirements.md#5-choosing-a-base)): its oid is a prerequisite of its
repo-key like a bundle base, its gap subject is its target, and its repository
row lists no bundle for it. Each commit fetched from a code base is named
`refs/bases/<oid>` in `repo/<repo-key>/`. A shallow code base supplies every
base it holds, as a full one does; `repo/<repo-key>/` is then shallow at that
base, as git records it.
[§DF-shallow-code-base](docs/decisions/functional/shallow-code-base.md#df-shallow-code-base-a-shallow-code-base-supplies-the-bases-it-holds) A missing base keeps out only what
needs it: `repo/<repo-key>/` holds each bundle whose every prerequisite is in a
supplied code base or carried by another bundle it holds, a tip of that bundle
or a commit its reached item lists in `carries`, and each commit held at zero
distance found the same way.
[§DF-bundle-carries](docs/decisions/functional/bundle-carries.md#df-bundle-carries-a-bundle-holds-every-commit-it-carries) The repository row says `materialized:
false` only when nothing of the repo-key resolves.
[§DF-thin-bundles](docs/decisions/functional/thin-bundles.md#df-thin-bundles-bundles-are-self-contained-unless-a-custodian-retains-the-base)
A revision the query names is held only as an item of a reached record whose
status is `held` or `held_dependent`. When no reached record holds it, as for a
revision that was only linked or observed under `warn`, its bytes are missing:
its gap is `missing_required` with its target as subject, and the result's
item is `unheld`, so its receipt is `null`
([§FS-output.3](requirements.md#3-historresultv1) items 2 and 4).
[§DF-unheld-revision-restore](docs/decisions/functional/unheld-revision-restore.md#df-unheld-revision-restore-a-revision-no-record-holds-is-a-gap-not-a-receipt)
Every code id `BUILD.json` lists is an object of some `repo/<repo-key>/` or a
gap. A commit reaches `repo/` only as bytes a reached record holds: a held
bundle, its tips and ancestors, a commit held at zero distance, or a
prerequisite fetched for them. A commit a reached record only names, as a pull
request's `lands` names the commit it landed or a disposal its `head` a remote
keeps ([§FS-workspace.2](requirements.md#2-disposal) item 3), is in no `repo/` until a record
holds it, such as a keep of the base branch after the merge, which the walk
reaches as the commit's oldest holder even when the branch moved on before the
keep ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 2). Each such code id
that no other gap names has the gap `code_unheld` with the revision as subject
and no evidence; it never refuses, and the result's item stays as the other
gaps make it.
[§DF-restore-code-gaps](docs/decisions/functional/restore-code-gaps.md#df-restore-code-gaps-a-code-id-no-repo-holds-is-a-gap-that-never-refuses)

### 6. Scope images

A scope image is a vault ([§FS-vault](requirements.md#fs-vault-a-directory-readable-in-ten-years-without-histor)) whose chain is the prefix through the
later of the `--at` cut and the last erasure record, and which omits
tombstoned bytes. It holds no scope file; it is read with `--store`.

An authorized scope-image restore, export/handoff or re-enrollment carries the
epoch identity, authenticated cumulative control and required checkpoint
evidence, with verifier trust pinned outside the untrusted package. The
accompanying control is a sibling artifact, keeping the v1 vault entries
unchanged. An enrolled replica with missing/invalid epoch control refuses
authorized recovery, ordinary replica reads, repair and admission; it never
silently falls back to an ordinary chain-only interpretation. Data/control
restore and revocation/decision replay are one recovery operation.

Restore from a replica epoch: the image carries the epoch's signed control
record with the cumulative carried set, without which the restore is not an
authorized recovery; targets the chain references are erased by the owner
after the restore; the rest are kept as withheld hashes that `keep`,
`reindex` and import refuse.

The image of an enrolled replica epoch ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records)) is therefore an epoch
package. NEW-DIR holds `<scope_id>.e<N>/`, the v1 vault with its entries
unchanged, and `epoch/`, an epoch directory ([§FS-scope-file.3](requirements.md#3-keys) item 6)
holding `epoch.json`, `epoch.json.sig`, `witness.jsonl` and `manifest.json`,
copied byte for byte from the epoch directory the scope file's
`[replica] control` names: the control and its signature as they were
verified, and the witness file and manifest each opened through the safe
opener ([§FS-replica.9](requirements.md#9-the-sender) item 2) before anything is staged and streamed with
no size limit of their own. The epoch's id is the `epoch` the scope file
pins and its `epoch.json` binds, and the vault's name repeats it. Both parts
are staged under one staging directory, synced, and published by the one
no-replace rename
([§FS-restore.3](requirements.md#3-publication)), so data and control arrive together or not at all. The
verifier pin is never inside the package: the restoring scope file names it.
Restore refuses as unauthorized, `epoch_control_invalid` before anything is
staged, when any of the four files is missing or refused by the safe opener
or the control does not verify. A restored origin, or a re-enrolled home,
names `epoch/` in its `[replica] control`, so its withheld carried hashes
stay withheld, and a re-enrolled home's first epoch control carries the
package's carried set forward. A restored origin's sender learns no carried
set until it accepts an epoch's record ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 3), and a
re-enrolled home relays none for its first epoch, so the owner erases each
carried target the restored chain references before the first send: until
then the unit of a record naming one meets bytes the origin lacks and no
erasure withholds, `bytes_missing` ([§FS-replica.5](requirements.md#5-commit-units) item 2), and sends
nothing. [§DF-replica-epochs](docs/decisions/functional/replica-epochs.md#df-replica-epochs-recovery-opens-a-new-epoch-and-erasures-carry-forward)

### 7. The recovery check

```sh
histor restore --scope "$S" "$W" --to ./recovered --code-base ./custodian
sha256sum ./recovered/prompts/"$PROMPT_SHA".md ./recovered/configs/"$CONFIG_SHA".json
rhei verify "./recovered/archives/$ARCHIVE_SHA.tar" --digest "$MANIFEST_SHA" --json
git -C "./recovered/repo/$REPO_KEY" diff "$REVIEWED" "$LANDED"
cat ./recovered/BUILD.json
```

`LANDED` is in `repo/` only when a reached record holds it, as
`histor keep --scope "$S" --repo "$CHECKOUT" main` does after the merge;
otherwise the manifest carries its `code_unheld` gap ([§FS-restore.5](requirements.md#5-missing-bytes)).

## FS-verify: check a vault, locally

`histor verify [SELECTOR] [--at RECORD] [--witness-file FILE] [--require-witness] [--code-base REPO]...`

### 1. Local only

Verify is read-only and local-only: it never fetches, publishes or updates a
cache, the index included. Its answer is a pure function of local bytes.
[§DF-local-verify](docs/decisions/functional/local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports)

### 2. What it checks

1. The chain from `HEAD` (or the `--at` cut) to genesis: every record's hash
   equals its name, its bytes are canonical, its shape is valid, its parent
   exists and its `seq` is the parent's plus one. Its policy follows its
   kind, else `record_invalid`: a `bind`, `capture` or `loss` names a
   non-null policy, and a genesis, `declare`, `erase-intent` or
   `erase-complete` a null one; each `erase-complete` names in its `intent`
   an earlier `erase-intent` of the chain that no earlier `erase-complete`
   names, with identical `targets`, `reason_code` and `authority_ref`. These
   rules need no pin; which policies a scope allows is checked at a home's
   admission ([§FS-replica.6](requirements.md#6-admission) item 2).
   [§DF-replica-policy-kinds](docs/decisions/functional/replica-policy-kinds.md#df-replica-policy-kinds-each-record-kind-carries-a-policy-exactly-where-histors-writer-puts-one)
2. The vault's format and the scope identity: every record carries the
   scope's configured id or, with `--store` alone, its genesis's (the oldest
   readable record's when the chain is broken), never `HEAD`'s; a record that
   differs is `scope_mismatch`, and that id is the reported `scope`. The walk
   to the genesis follows each record's stored `parent`, so a record that
   fails its own checks does not hide the genesis behind it; with no readable
   `HEAD` there is no chain, and `--store` alone reports `scope` `null`.
   [§DF-unplaced-witness](docs/decisions/functional/unplaced-witness.md#df-unplaced-witness-a-given-checkpoint-is-always-read-even-without-a-chain)
3. Objects: presence, hash, native verification of archives, and bundle
   dependencies against each supplied `--code-base`. A commit held at zero
   distance is a dependency too: its own oid is a prerequisite of its
   repo-key as restore reads it ([§FS-restore.5](requirements.md#5-missing-bytes)), so it is
   checked like a bundle base. A prerequisite another held bundle supplies,
   as its tip or as a commit its item lists in `carries` below that tip, is
   no dependency at all, as restore resolves it without a code base: it is
   neither `external_dependency_unchecked` nor, whatever `--code-base` holds,
   `dependency_missing`.
   [§DF-bundle-carries](docs/decisions/functional/bundle-carries.md#df-bundle-carries-a-bundle-holds-every-commit-it-carries) With a selector, the
   object checks cover that entity's closure only: the objects of every
   record `log` lists for it ([§FS-log.1](requirements.md#1-selection)) and of every record the walk trace and
   restore make for it reaches ([§FS-trace.9](requirements.md#9-what-the-walk-reads) items 1-2, [§FS-trace.10](requirements.md#10-resolving-the-query)), so a selector
   that verifies `ok` never traces or restores into a corrupt or missing
   object at the same cut.
   [§DF-verify-covers-the-walk](docs/decisions/functional/verify-covers-the-walk.md#df-verify-covers-the-walk-a-selector-verifies-what-its-walk-reaches) Native verification runs
   the installed verifier as keep does ([§FS-keep.6](requirements.md#6-native-archives)) on each held archive, once
   per archive and recorded digest, against a private copy staged outside the
   vault: a rejection is `native_verify_failed`, and a verifier that does not
   support the evidence adds no finding. The verifier is looked up before any
   copy is staged: with none installed, nothing is staged and each archive is
   informational `external_dependency_unchecked`, as is one whose copy cannot
   be staged or for which no verifier found can be started. A tree's
   `bundle` entry whose object has no git bundle header within the fixed
   bound restore reads one by is `record_invalid`, since restore could not
   place it. A record's policy and body are JSON histor reads as its own,
   so one whose object's check passed but whose bytes are not canonical
   JSON, or not JSON at all, is `record_noncanonical`
   ([§FS-canonical-json.5](requirements.md#5-reading)), whole and by a selector whose closure holds it.
   Verify reads on only an object whose presence and hash check
   passed, and checks it again in the pass that reads it; a read that then
   fails, for memory, I/O or bytes changed meanwhile, refuses verify with
   `io_failed` rather than leave a check unrun.
4. Erasures, the index and the witness ([§FS-witness.4](requirements.md#4-verifying)).
5. A replica epoch, when the scope file carries a `[replica]` table
   ([§FS-scope-file.3](requirements.md#3-keys) item 6): verify reads the epoch's control, `epoch.json`
   and `epoch.json.sig` in its epoch directory, from local bytes and checks it
   with the pinned `control_verifier` before anything else. Each carried
   target that a record of the chain names is informational `erased`, with
   the newest such record, per the epoch's control record. A missing or
   invalid control is the failing finding `epoch_control_invalid`, then
   verify's only finding: it never falls back to the chain alone
   ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records)).

### 3. Findings

Rows `{code, record, object, detail}`, sorted by `(code, record, object)`.

| Always failing | Codes |
|---|---|
| chain | `head_missing`, `record_hash_mismatch`, `record_noncanonical`, `record_invalid`, `parent_missing`, `sequence_invalid` |
| identity and format | `scope_mismatch`, `unsupported_version` |
| objects | `object_missing`, `object_mismatch`, `native_verify_failed`, `dependency_missing` |
| erasure and index | `erase_pending`, `index_inconsistent` |
| witness | `witness_ahead`, `witness_conflict`, `witness_foreign`, `witness_invalid_signature` |
| replica | `epoch_control_invalid` |

Informational: `erased`, `erased_present`, `external_dependency_unchecked`,
`orphan_staging`, `unreferenced_object`, `index_missing`, `index_stale`.
`erased_present` is a vault still holding the bytes of a target its chain's
completed erasure names, as a replica does until the owner's decision
([§FS-replica.10](requirements.md#10-erasure-at-home)).

`index/` and `refs/` are derived alike: a derived file that is absent,
`index/head` or a `refs/work` entry the chain expects, is `index_missing`; one
present but wrong, or naming no work in the chain, is `index_inconsistent`.
`index/head` naming a record of the chain older than `HEAD` is
`index_stale`: the derived files describe that record, as a writer
interrupted after step 7 of [§FS-append.1](requirements.md#1-order) leaves
them, and the `refs/work` entries are checked against the chain from it. With
`index/head` absent, the `refs/work` entries are still checked, against
every record of the chain, since an index built for any of them may have
left them: an entry naming no work in the chain, or holding no record of the
chain whose `work` names its work, is `index_inconsistent` as it is with
`index/head` present. The next append or reindex rebuilds them.
[§DF-local-verify](docs/decisions/functional/local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports)

A supplied inadequate `--code-base` fails with `dependency_missing`; an
unsupplied optional one is honestly `external_dependency_unchecked`.

### 4. Exit

`histor.verify.v1` on stdout. Status `ok` and exit 0 when no failing finding
exists; status `failed` and exit 1 otherwise. A completed erasure verifies 0.
`--require-witness` exits 1 unless the witness state is an authenticated,
independent `equal`.

## FS-erase: container-aware erasure with a tombstone

`histor erase object:<64hex> --reason TEXT [--reason-code CODE] [--dry-run]`

### 1. Arguments

1. Erase takes one authorized, full 64-digit object id, never a record or an
   abbreviation; anything else is exit 2. The scope must hold or register
   the object: its closure ([§FS-erase.4](requirements.md#4-registered-containment)) reaches a record of the scope,
   so a member held only inside an archive is erased by its own hash. Bytes
   in `objects/` that no record names, a crash's leftover
   ([§FS-append.2](requirements.md#2-crashes) item 1), are held too: erased
   alone, with an empty blast radius.
   [§DF-erase-crash-leftover](docs/decisions/functional/erase-crash-leftover.md#df-erase-crash-leftover-erase-removes-the-bytes-a-crash-left-behind)
   An object the scope neither holds, references nor registers is
   `selector_invalid`, exit 2.
2. CODE is `owner_request` (the default), `secret_exposure`,
   `privacy_removal` or `retention_request`.
3. `--dry-run` computes and prints the closure, the blast radius, and changes
   nothing.

### 2. Sequence

1. Under the lock, compute the registered containment and derived-copy
   closure. Every opaque archive that contains the target is in it, whole.
2. Store the reason text as an object.
3. Durably commit `erase-intent`, which immediately withholds the closure's
   bytes from every reader.
4. Delete the registered copies and object bytes, with fsync.
5. Append `erase-complete`.

Both records carry the erasure header ([§FS-records.6](requirements.md#6-erasure-header)). The result is
`histor.result.v1` whose `record` is the `erase-complete` record.

### 3. Rules

1. An interrupted erasure is pending and fails verify with `erase_pending`.
   The same erase retried resumes it: a byte file or shard directory already
   gone counts as deleted, so a scope image taken while it was pending, which
   omits the tombstoned bytes ([§FS-restore.6](requirements.md#6-scope-images)), completes it with a retry
   in the image. A retry that fails appends nothing, so stdout stays empty
   ([§FS-cli.5](requirements.md#5-the-store-is-never-silent-about-a-change) item 2). A
   completed one verifies 0, and every trace that needed the bytes becomes
   `partial` with the gap `erased`.
2. Nothing resurrects an erased hash: not a retry, `reindex`, a live-source
   keep, nor `--at` an older cut. Required erased bytes cannot be re-imported
   to issue held custody: a keep whose live source still has them refuses
   with `erased`, exit 1, and with `--allow-loss` loses that file alone
   ([§FS-workspace.3](requirements.md#3-loss)). No body registers an erased
   member in `details.contains`: an archive or a bundle holding one is
   refused `erased` whole ([§FS-keep.6](requirements.md#6-native-archives) item 5,
   [§FS-revisions.6](requirements.md#6-constructing-a-bundle) item 4).
3. Archives are removed whole, never repacked.
4. Unknown copies, producer stores and other scopes are outside the claimed
   closure. An external copy counts as erased only with a registered deletion
   acknowledgement.
   For an enrolled home replica ([§FS-replica.10](requirements.md#10-erasure-at-home)), that acknowledgement is the
   host-signed execution acknowledgement {scope, epoch, intent,
   targets_digest, milestone: live_removed, snapshot}, verified by the
   protected sender against a pinned verifier and bound to the intent and its
   target digest; it attests that the live replica no longer holds the
   targets, not that snapshots or backups have expired. A signed authorization
   or an empty file named by the intent alone is not one.

### 4. Registered containment

A body registers containment in `details.contains`, rows `{container,
member}`, and derived copies in `details.derived`, rows `{from, to}`. The
closure starts at the target and adds every container of a member in it and
both sides of every derived copy touching it, until nothing changes. Both
erasure records name the works of every record that references a closure
object. `--dry-run` answers `noop` with one item per closure object and per
record that references one, its blast radius. An archive keep registers
its members ([§FS-keep.6](requirements.md#6-native-archives) item 5), and a revision keep the blobs of its
bundle ([§FS-revisions.6](requirements.md#6-constructing-a-bundle) item 4).

## FS-reindex: rebuild what is derived

`histor reindex`

Under the lock, reindex rebuilds `index/` and `refs/` from the authoritative
history, respecting erasures and a restored replica epoch's withheld carried
hashes ([§FS-restore.6](requirements.md#6-scope-images)), and removes the leftovers in `tmp/`
([§FS-append.2](requirements.md#2-crashes) item 1). It never touches
`objects/`, `records/` or `HEAD`. `refs/work/<32hex>` holds `record:<64hex>` and a LF: the newest record
whose `work` array names that work. The result is `noop` with `record` set to
`HEAD`.

## FS-scope-file: one owner's declarations

### 1. Location and effect

The scope file is `~/.config/histor/scopes/<name>.toml`. Today's file affects
future captures only: every observation retains its effective policy as an
immutable, erasable `histor.policy.v1` object, and answers read that object,
never the current file. The object is `{schema, scope}`, where `scope` holds
the file's keys and tables as JSON under their own names: the retained
`[links]` table is `scope.links`. [§DF-one-scope-vocabulary](docs/decisions/functional/one-scope-vocabulary.md#df-one-scope-vocabulary-one-scope-file-with-no-one-value-settings)

### 2. Generic defaults

`histor init S` writes:

1. no enrolled sources unless `--sources` selects them;
2. `bundle = "self-contained"` with no custodian;
3. `on_failure = "refuse"`;
4. both link carriers on, and model and cost publication off;
5. witness `off`;
6. no hooks or repository configuration installed.

A scope that enrolls no producer source (rhei off and no agent harness) can say
nothing about how code was produced, so its answers carry the coverage row
`producer-sources` in state `not_enrolled` and are `partial`, never `complete`
([§FS-trace.9](requirements.md#9-what-the-walk-reads)). [§DF-no-producer-is-partial](docs/decisions/functional/no-producer-is-partial.md#df-no-producer-is-partial-a-scope-with-no-producer-source-never-answers-complete)

`--sources agents` enrolls the agent harnesses histor's adapter knows
(`claude-code`, `codex`, `antigravity`) with coverage profile `agents-v1`
requiring `sessions`; `rhei` enrolls rhei with profile `rhei-v1`; `both` does
both with profile `combined-v1`. The rhei profiles require `workspace`,
`rhei-prompts`, `accounting`, `accounting-transcripts`, `reviewed-code` and
`produced-code`.

When rhei is enrolled, `init` also writes a session locator for each harness
whose store it knows, under the `HOME` it runs with: `[agents.claude-code]`
`locators = ["<HOME>/.claude*/projects/*/{id}.jsonl"]` and `[agents.codex]`
`locators = ["<HOME>/.codex/sessions/*/*/*/rollout-*-{id}.jsonl"]`. Without
`HOME` it writes none. [§DF-sessions-located-by-id](docs/decisions/functional/sessions-located-by-id.md#df-sessions-located-by-id-a-session-without-a-transcript-path-is-located-by-its-native-id)

### 3. Keys

A synthetic example of a full scope file:

```toml
schema             = "histor.scope.v1"
scope_id           = "0123456789abcdef0123456789abcdef"
name               = "example"
default_forge_host = "forge.example"

[sources]
rhei                     = true
agents                   = ["claude-code", "codex"]   # praktor harness names
forge                    = "github"
ephor                    = true
ephor_retirement_archive = false   # phase 2
akoe                     = false   # after confinement

[enrollment]
origins           = ["plans"]
sessions          = "accounting"   # phase 1: only sessions an ingested root's accounting names
instruction_files = ["AGENTS.md", "CLAUDE.md"]

[agents.claude-code]
locators = ["/srv/agent/.claude/projects/*/{id}.jsonl"]

[origins.plans]
id         = "00000000000000000000000000000001"
plan_roots = ["/srv/work/*/panta"]
exclude    = []

[repositories.app]
id            = "local:00000000000000000000000000000002"
aliases       = ["forge.example/acme/app"]
paths         = ["/srv/work/app/main"]
object_format = "sha1"

[coverage]
profile = "combined-v1"
require = ["workspace", "rhei-prompts", "accounting", "accounting-transcripts",
           "reviewed-code", "produced-code"]

[revisions]
roles      = ["reviewed", "produced", "superseded"]
on_failure = "refuse"
bundle     = "thin"
custodians = ["app-main"]

[custodians.app-main]
repository = "local:00000000000000000000000000000002"
refs       = ["refs/heads/main"]
retains    = "observed-ancestors"
locator    = "https://forge.example/acme/app.git"

[links]
commit_trailer = true
pr_description = true
pr_models      = false
pr_cost        = false

[witness]
mode = "off"   # off | append-only | git-backup
```

1. `on_failure` is `refuse` or `warn`; `bundle` is `self-contained` or `thin`.
2. `[witness]` takes `path` for `append-only` (a file appended to) and
   `git-backup` (a git repository), and `verifier` for an authenticated,
   independent verifier ([§FS-witness.2](requirements.md#2-modes-and-independence)).
3. An unknown key or value refuses, exit 2.
4. `[agents.<harness>] locators` names, for a harness of
   [§FS-scope-file.2](requirements.md#2-generic-defaults), where its session files are found. Each pattern
   has `{id}` replaced by a session's native id, then expands like a plan-root
   pattern (`*` and `?` within one component, byte order). Each regular file
   the patterns find, in locator order, then byte order, is a candidate, and
   the session's transcript is chosen among them by their bytes and the
   session's start record ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)), never by order alone. A
   native id holding `/`, `*`, `?`, `{` or `}`, or starting with `.`, matches
   nothing. [§DF-sessions-located-by-id](docs/decisions/functional/sessions-located-by-id.md#df-sessions-located-by-id-a-session-without-a-transcript-path-is-located-by-its-native-id)
5. An origin is a rhei source: a scope file that declares one (an
   `[origins.<name>]` table or a name in `[enrollment] origins`) without
   `[sources] rhei = true` refuses, exit 2, so a scope that does not enroll
   rhei holds no rhei root, and every scope that holds one has the session
   locators of [§FS-scope-file.2](requirements.md#2-generic-defaults). [§DF-origin-needs-rhei](docs/decisions/functional/origin-needs-rhei.md#df-origin-needs-rhei-a-scope-holds-a-rhei-root-only-when-it-enrolls-rhei)
6. `[replica]` marks the scope's vault as an enrolled replica epoch, at a home
   or on an origin restored from one. `control` names the epoch directory,
   one per epoch, with fixed names: `epoch.json` and `epoch.json.sig`, the
   epoch's control record and its signature ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 1), and,
   where a restore or a handoff needs them, `witness.jsonl`, the epoch's
   witness file, and `manifest.json`, the signer's manifest
   ([§FS-restore.6](requirements.md#6-scope-images)). It is not the receiver's control mount
   ([§FS-replica.3](requirements.md#3-layout-and-staging) item 6), where the same signed record is
   `epochs/<scope_id>.e<N>.json`: the site lays out an epoch directory for
   each reader on the host, and a restored package's `epoch/` is one.
   `control` is an absolute path: a relative one would be read against
   whatever directory a reader runs in, and refuses, exit 2.
   `control_verifier` is
   `<program>@sha256:<64hex>`, pinned as a witness verifier is
   ([§FS-witness.4](requirements.md#4-verifying)). `epoch` is the epoch's number, a positive integer, which
   the control must bind ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 5): the scope file, not the
   epoch directory, says which epoch the vault is. A table without all three
   keys refuses, exit 2.
   Like every table it enters the policy object ([§FS-scope-file.1](requirements.md#1-location-and-effect)), so a
   restored origin's policy id changes, and its re-enrollment pins the new
   one.

### 4. Rules

1. **Patterns.** Plan-root patterns expand in byte order at capture time.
   A root that several of an origin's patterns find, as `/srv/work` and
   `/srv/work/*` both find `/srv/work/p1`, is one root: `keep --all` keeps it
   once, found by the first of those patterns in declaration order, and
   `--dry-run` counts it under that pattern alone ([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 3).
   [§DF-root-found-once](docs/decisions/functional/root-found-once.md#df-root-found-once-a-root-several-plan-root-patterns-find-is-kept-once)
2. **Repository ids.** Every repository has an opaque `local:<32hex>` id, even
   when hosted; forge names are time-qualified aliases. Forks stay distinct,
   and declared replicas share an id. An ambiguous alias reuse refuses.
3. **One block per repository.** Each repository a scope keeps has its own
   `[repositories.*]` block and, under `thin`, its own custodian block.

### 5. Ownership

1. Ownership comes only from explicit declarations ([§FS-privacy.2](requirements.md#2-ownership-and-isolation)).
2. **Writes.** An explicit scope never overrides a different known owner, and
   conflicting declarations refuse.
3. **Reads.** A read resolves exactly one authorized match, with no implicit
   cross-owner union.
4. **Forge repositories.** A `pr:` or `issue:` target is declared only by the
   `aliases` of a `[repositories.*]` block, as `<host>/<owner>/<repo>`; no
   remote URL declares it. A forge target no authorized scope declares
   refuses with `ownership_unknown`, exit 1, and `detail` names the
   `<host>/<owner>/<repo>` and the `aliases` key it is added to.
   [§DF-declared-aliases](docs/decisions/functional/declared-aliases.md#df-declared-aliases-a-forge-repository-is-an-alias-the-owner-declares)

## FS-vault: a directory readable in ten years without histor

### 1. Layout

```text
~/.local/share/histor/<scope>/          mode 0700
  VAULT_FORMAT                          "histor.vault.v1\n"
  lock                                  advisory exclusive lock
  HEAD                                  "record:<64hex>\n"            authoritative
  objects/sha256/<2>/<62>.zst           one zstd frame per object      authoritative
  records/sha256/<2>/<62>.json          canonical record bytes         authoritative
  refs/work/<32hex>                     derived, rebuildable
  index/                                derived, rebuildable
  tmp/                                  same-filesystem staging
  witness/last-published.json           optional
```

`<scope>` is the scope's name. Any other `VAULT_FORMAT` is
`unsupported_version`. [§DF-git-layout](docs/decisions/functional/git-layout.md#df-git-layout-storage-follows-gits-layout-and-keeps-erasable-data-in-bodies)
A directory is a vault when it holds `VAULT_FORMAT` or `HEAD`. A path that
holds neither, an empty directory included, is no vault: every verb reports it
as for a path that does not exist, `scope_unknown`, exit 1 ([§FS-cli.3](requirements.md#3-which-scopes-a-call-may-see) item 4).
A vault whose `VAULT_FORMAT` is missing or names another version is
`unsupported_version`.
[§DF-no-vault](docs/decisions/functional/no-vault.md#df-no-vault-a-directory-without-vault_format-or-head-is-no-vault)

**Replicas.** A replica vault holds exactly the v1 entries above. It lives in
the site-chosen receiving tree of one (machine, organization), never under
`~/.local/share/histor/`, and is named `<scope_id>.e<N>`, the full 32-hex
scope id and the epoch: one sibling vault per epoch of the scope. It is
group-readable, its directories 02750 and its files 0640, whatever the process
umask: the setgid bit and the group come from the tree's root, which the site
creates setgid, and histor creates every file and directory with an explicit
mode and refuses to receive under a umask that masks any bit of those modes.
Buffers, the ledger and the epoch's control live outside the vault directory;
`tmp/` keeps its staging role. [§FS-replica.3](requirements.md#3-layout-and-staging)

### 2. Readable without histor

The vault is readable with `zstd`, `jq`, `tar`, `git` and `sha256sum` alone.
To check a record, hash the file: `sha256sum records/sha256/ab/<62>.json`
prints `ab<62>`. `jq` is for reading; its re-serialization is never a hash
check, because it may rewrite DEL as `\u007f`.

## FS-canonical-json: one byte form for everything histor writes

Every histor-owned structured object, record and JSON response is canonical
JSON.

### 1. Encoding

UTF-8 with no BOM and no Unicode normalization. Object keys are ASCII, unique
and sorted by byte, recursively. There is no insignificant whitespace, and
exactly one trailing LF, which is part of the hash.

### 2. Escapes

`\"` and `\\`; `\b`, `\t`, `\n`, `\f` and `\r` for those five controls; every
other U+0000–U+001F as lowercase `\u00xx`. `/`, DEL and every other scalar
value stay literal.

### 3. Numbers

No floats. Bounded line, version and exit values are JSON integers from 0 to
2³¹−1. uint64 counts, `seq`, byte counts and micro-USD are canonical decimal
strings: zero is `"0"`, with no sign and no leading zeros. An unknown value is
`null`, never 0.

### 4. Times

A time is `null` or `YYYY-MM-DDTHH:MM:SS.ffffffZ` in UTC. The producer's
original spelling stays in the raw evidence. Order comes from sequence, never
from timestamps.

### 5. Reading

Bytes histor reads as its own must already be canonical: re-serializing them
yields the same bytes, or the record is `record_noncanonical`.

## FS-objects: exact bytes and the trees that list them

### 1. Objects

1. An object id is the SHA-256 of the uncompressed original bytes. It is
   stored at `objects/sha256/<2>/<62>.zst` as one zstd frame with no
   dictionary; compression parameters are not hashed.
2. Native tars, transcripts, settings and bundles are never repacked.

### 2. Trees

A tree is the structured object `{schema: "histor.tree.v1", entries}`. Each
entry has `bytes`, `kind`, `mode`, `object` and exactly one of `path` (valid
UTF-8) or `path_b64` (unpadded standard base64 of the raw path bytes).

1. **Order.** Entries are sorted by raw path bytes.
2. **Refusals.** Duplicate, traversing, absolute, empty, `.`, `..` and NUL
   paths are rejected.
3. **Modes.** `"100644"`, `"100755"` and `"120000"`; a symlink's target is
   stored as an object. `"040000"` marks a directory, with `object: null` and
   `bytes: "0"`. Modes follow git: a file is `"100755"` when its owner's
   execute bit is set and `"100644"` otherwise; no other permission bit is kept.
   [§DF-git-modes](docs/decisions/functional/git-modes.md#df-git-modes-file-modes-follow-git-and-an-empty-directory-is-an-entry)
4. **Kinds.** `kind` says what the bytes are: `file`, `directory`, `symlink`,
   `prompt`, `config`, `transcript`, `archive`, `bundle` or `forge`. A kind
   agrees with its entry's mode: `directory` has `"040000"`, `symlink` has
   `"120000"`, and every other kind a file's mode, `"100644"` or `"100755"`,
   since restore places an entry by its kind ([§FS-restore.2](requirements.md#2-layout) item 4). A tree
   with an entry whose kind contradicts its mode is invalid, so verify
   reports it `record_invalid` rather than `ok` ([§FS-verify.2](requirements.md#2-what-it-checks) item 1), and a
   symlink is never kept as a `prompt` or a `config`.

### 3. Omissions

Omissions live in the event body's `omitted` list as `{path|path_b64, reason}`,
so an omitted sensitive path can be erased without losing the tree. No path
appears both held and omitted. A special file, a FIFO, socket or device, has
no bytes a tree can hold: wherever a capture meets one it is omitted with
reason `special-file`. [§DF-dispose-omits-special-files](docs/decisions/functional/dispose-omits-special-files.md#df-dispose-omits-special-files-a-disposal-omits-every-special-file-in-its-boundary)

## FS-records: the immutable chain

### 1. Shape

A record is `{schema, scope, seq, parent, kind, work, policy, tree, body, objects, erasure}`
with `schema: "histor.record.v1"`, `scope` the 32-hex scope id, `policy`,
`tree` and `body` object ids or `null`, and `erasure` the erasure header or
`null`.

### 2. Kinds

`genesis`, `bind`, `capture`, `observe`, `declare`, `loss`, `erase-intent` and
`erase-complete`.

### 3. Genesis and links

1. Genesis has `seq: "0"` and `parent: null`, with `policy`, `tree`, `body`
   and `erasure` all `null`, and `work` and `objects` empty.
2. Every later record has one `parent` and a `seq` equal to the parent's plus
   one. A second parent, or any other shape violation, is `record_invalid`.

### 4. Arrays

`work` and the transitive `objects` list are sorted and unique. `objects`
names every object the record depends on: its policy, tree, body and
everything they reference.

### 5. Event bodies

1. An event body is `{schema: "histor.event.v1", source, observed_at, source_event_id, relations, coverage, omitted, details}`.
2. A source descriptor is `{origin, kind, native_id, adapter_version}`.
3. Sensitive native ids, paths, relations, coverage details and free text live
   in erasable bodies, never in record headers.

### 6. Erasure header

`{targets, reason_code, authority_ref, intent}`: the sorted object ids of the
closure, the reason code, the authorization reference (`null` for the owner's
own call), and, in `erase-complete`, the `erase-intent` record id (`null` in
the intent itself). The free-text reason is an object referenced from the
body.

## FS-append: the durable append

### 1. Order

Every record is published in this order:

1. Take the exclusive scope lock.
2. Verify the authoritative `HEAD` and the effective erasures.
3. Take a coherent, immutable or quiescent source inventory.
4. Stage, hash and validate the objects.
5. fsync the files, and the new or touched directory links after each rename.
6. Publish and fsync the record.
7. Atomically publish and fsync `HEAD`.
8. Only then report custody.

Updates to `refs/` and `index/` follow, and they cannot retract anything.
They leave the derived files built for the new `HEAD`: an index current at
the old `HEAD` moves to the new record, and one a crash or a hand edit left
stale, missing or inconsistent is rebuilt from the chain as reindex rebuilds
it ([§FS-reindex](requirements.md#fs-reindex-rebuild-what-is-derived)), so no interruption outlives the next append.
[§DF-append-rebuilds-index](docs/decisions/functional/append-rebuilds-index.md#df-append-rebuilds-index-every-append-leaves-the-index-current)

A call that publishes no record at step 6 (a refusal such as
`inventory_changed`, a failure, a reused receipt) removes every object file
its step 4 created before it releases the lock, so the store is as it was and
stdout stays empty ([§FS-cli.5](requirements.md#5-the-store-is-never-silent-about-a-change) item 2). An object file that was already there
stays. Only a crash leaves staged objects behind, as informational
`unreferenced_object` findings; later appends and reindex leave them, and
erase removes one by its id ([§FS-erase.1](requirements.md#1-arguments) item 1). [§DF-refusal-leaves-no-objects](docs/decisions/functional/refusal-leaves-no-objects.md#df-refusal-leaves-no-objects-a-call-that-appends-no-record-leaves-no-object)

Step 4 streams. Each source file is read once, under the lock, and hashed as
it is staged in `tmp/` through one fixed buffer, so the bytes an id names are
the bytes held and a keep's memory does not grow with a file's size. A file
that vanished or became a symlink since the walk refuses with
`inventory_changed`, except that a rhei root's file that vanished, and
that no row of the record is read from, is omitted as `vanished`
([§FS-workspace.3](requirements.md#3-loss)). A repeat of the same observation discards what it staged,
except what repairs a missing or corrupt object
([§FS-append.3](requirements.md#3-idempotency) item 4). Checking an object, before a
record names it, before a receipt is reused, or in verify, streams it too, and
so does reading one: `show --raw`, restore and a scope image
([§FS-restore.6](requirements.md#6-scope-images)) check an object through that
buffer before writing any of it, then copy its bytes, or for an image its
frame, through it, and a bundle's header is read without its pack, so none of
them holds an object whole.
[§DF-capture-identity](docs/decisions/functional/capture-identity.md#df-capture-identity-a-capture-is-recognized-by-a-time-free-identity)

### 2. Crashes

1. A crash before step 7 leaves an orphan that confers no receipt. Every
   writer stages in `tmp/` only under the lock, so what a crashed writer left
   there is no writer's: the next append removes it once it holds the lock,
   before it stages, and so does reindex. Until then verify reports it as
   `orphan_staging`; a record file `HEAD` does not reach stays.
   [§DF-staging-reclaimed](docs/decisions/functional/staging-reclaimed.md#df-staging-reclaimed-the-locks-next-holder-reclaims-staging)
2. After step 7, a lost response is recovered by retrying, which returns the
   existing receipt.
3. There is no timestamp lock-stealing and no unsafe durability claim; a
   writer waits for the lock.
4. A failure after `HEAD` is renamed, while fsyncing it, leaves `HEAD` naming
   the record without durable custody. The call still reports the record,
   with a null receipt and the error, exit 1, and takes no step that relies
   on that `HEAD`: no witness publication, no launch under a bind, no
   deletion under an erase-intent. A retry reuses the record and fsyncs
   `HEAD` before it returns the receipt.
   [§DF-local-verify](docs/decisions/functional/local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports)

### 3. Idempotency

A repeat is the same observation when all of these match: scope and origin,
observation identity, inventory, historical policy, work, role, review
identity, and asserted relations with their basis and evidence. Time alone
never makes a new observation.

1. **Reuse.** Before a receipt is reused, its object closure, required policy
   and body, dependencies and effective erasures are verified.
2. **Erased bytes.** Required erased bytes cannot be re-imported to issue held
   custody.
3. **Index.** A missing or stale index never establishes a fact. Readers use
   the authoritative records, or refuse until a rebuild.
4. **Repair.** A repeat whose staged bytes hash to an object the vault holds
   missing or corrupt publishes them in its place before the receipt is
   reused; a sound copy is left alone and the staged one discarded. Erased
   bytes are never repaired (item 2).
   [§DF-corrupt-is-not-missing](docs/decisions/functional/corrupt-is-not-missing.md#df-corrupt-is-not-missing-a-corrupt-object-is-named-as-corruption)

## FS-revisions: reviewed, produced and superseded code is held

### 1. Roles

1. Roles are `reviewed`, `produced` and `superseded`.
2. A role alone is never approval; the verdict evidence is. Approval of A
   never transfers to B or C: where `reviewed-code` is required, a produced
   head is graded on its own review, a copy a merged pull request lands on
   the review of the head it merged from, a copy that lands a work on the
   reviews of that work's heads, and a commit a held bundle carries on the
   review of that bundle's target ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 6).
   `keep --review` records a review row ([§FS-trace.5](requirements.md#5-json)) with `verdict`
   `null`: the role and the review id say a review of the commit happened,
   never how it ended, and no phase-1 source retains a verdict. The
   `reviewed-code` row grades custody of the reviewed commit, so it is
   `present` whatever the verdict; approval is read from a review row's
   verdict, and a `null` verdict is never approval.
   [§DF-role-is-not-a-verdict](docs/decisions/functional/role-is-not-a-verdict.md#df-role-is-not-a-verdict-a-review-recorded-by-role-has-no-verdict)
3. A review is of a commit, never of whatever `HEAD` is.
4. A review id names one commit. A keep that would bind a review id to a
   target other than the one an earlier record or the same call binds it to
   is exit 2 with `identity_conflict`, and nothing is changed; repeating the
   same binding is not a conflict. [§DF-one-commit-per-review](docs/decisions/functional/one-commit-per-review.md#df-one-commit-per-review-a-review-id-names-one-commit)

### 2. The review sequence

A caller holds code at review start, at completion, and before every direct
rewrite. [§DF-review-start-custody](docs/decisions/functional/review-start-custody.md#df-review-start-custody-reviewed-code-is-held-from-the-start-of-its-review)

```sh
# Review start: record immutable A and REVIEW_ID, then, before the reviewer runs:
histor keep --scope "$S" --repo "$WT" "git:$A" --as produced --work "$W" || exit 1
# Review completion, about A whatever HEAD is now:
histor keep --scope "$S" --repo "$WT" "git:$A" --as reviewed --review "$REVIEW_ID" --work "$W" || exit 1
histor keep --scope "$S" "rhei:$ROOT" --work "$W" || exit 1

# Before every direct rewrite:
histor keep --scope "$S" --repo "$WT" "git:$A" --as reviewed --review "$REVIEW_ID" --work "$W" || exit 1
histor keep --scope "$S" --repo "$WT" "git:$B" --as produced --work "$W" || exit 1
[ -n "$OLD" ] && { histor keep --scope "$S" --repo "$WT" "git:$OLD" --as superseded --work "$W" || exit 1; }
git -C "$WT" rebase --quiet "origin/$BASE"
C=$(git -C "$WT" rev-parse HEAD)
histor keep --scope "$S" --repo "$WT" "git:$C" --as produced --supersedes "git:$B" --work "$W" || exit 1
git -C "$WT" push --no-verify --force-with-lease="$BRANCH:$OLD" "$REMOTE" "HEAD:refs/heads/$BRANCH"
```

### 3. Rules

1. **Review start.** A is held before the reviewer runs, so an interrupted
   review still has its code. A stopped review supplies no approval.
2. **No target.** With no identifiable target, the answer is the gap
   `no_target`; today's `HEAD` is never substituted.
3. **OLD.** OLD is the full oid the lease uses. It is captured whenever it
   exists, even when it equals B.
4. **Missing objects.** They refuse before the rewrite, and histor never
   fetches into the user's source. A changed lease is a fresh observation on
   retry.
5. **One append for C.** C and its predecessor declaration are one append. If
   it fails, the push stops; a failed C capture cannot undo the local rebase.
   A rebase that changed nothing leaves C equal to B; the same call then
   declares no predecessor and the push goes on ([§FS-keep.3](requirements.md#3-roles-and-options) item 3).
6. **Hooks are bypassed.** A shipping script that pushes with `--no-verify`
   relies on these direct calls; the pre-push hook ([§FS-hook.2](requirements.md#2-pre-push)) covers
   everyone else.

### 4. Bundles

1. A revision is held as a git bundle. The generic default is a self-contained
   bundle; under `bundle = "thin"`, it is thin against declared custodian refs
   only. [§DF-thin-bundles](docs/decisions/functional/thin-bundles.md#df-thin-bundles-bundles-are-self-contained-unless-a-custodian-retains-the-base)
2. A **custodian** declaration commits an identified custodian, or its
   successor, to retain the required object and ancestor closure of observed
   tips, even after a ref is renamed or removed. A protected branch, URL or
   pull-request target alone is not that commitment.
3. A self-contained bundle is `held`; a thin one is `held_dependent`, with its
   custodian dependency in the item's `dependencies`.
4. A revision is the object its target names, which must peel to a commit,
   except a remote head a push replaces or deletes, which may be any object
   ([§FS-hook.2](requirements.md#2-pre-push) item 1). An annotated tag is held as itself, never peeled: the bundle's head is the
   tag object, with its commit's closure, and the item's target is the tag's
   oid. [§DF-tags-held-as-themselves](docs/decisions/functional/tags-held-as-themselves.md#df-tags-held-as-themselves-an-annotated-tag-is-held-as-the-object-it-is)
5. A bundle holds every commit it carries, not only its head: the item's
   `carries` lists, sorted, the canonical selectors of the commits reachable
   from the target and not from the bundle's prerequisites, other than the
   target itself, and is absent when there are none. A commit below a thin
   bundle's base stays the custodian's. [§DF-bundle-carries](docs/decisions/functional/bundle-carries.md#df-bundle-carries-a-bundle-holds-every-commit-it-carries)
6. A bundle needs every object below its head down to its prerequisites, and
   a shallow clone lacks the history below each commit it holds shallow,
   though git hides that cut. A revision whose bundle would reach such a
   commit therefore has missing objects, whatever the strictness: it refuses,
   or under `on_failure = "warn"` leaves a durable unheld observation
   ([§FS-keep.5](requirements.md#5-strictness)), as the pre-push hook does for a head it lacks ([§FS-hook.2](requirements.md#2-pre-push) item 3),
   and its detail names the commit and `git fetch --unshallow`. A bundle that
   stops above the cut, as a thin one may, is held as from any clone.
   [§DF-shallow-history-is-missing](docs/decisions/functional/shallow-history-is-missing.md#df-shallow-history-is-missing-a-shallow-clone-lacks-the-history-below-its-cut)

### 5. Choosing a base

1. Resolve the declared refs to full tips where the custodian holds them, and
   record the observation: at its `locator` with `git ls-remote`, which only
   reads, or, with no `locator`, in the repository itself, which is then the
   custodian. Patterns match as `git for-each-ref` matches them, with `*` and
   `?` inside one component. A tip whose commit the repository lacks has no
   merge base, and an unreachable locator gives no tips, so the bundle falls
   back to self-contained. [§DF-custodian-tips](docs/decisions/functional/custodian-tips.md#df-custodian-tips-custodian-tips-are-read-where-the-custodian-holds-them)
2. Expand the declared patterns in byte order.
3. For each tip, enumerate **all** merge bases with the revision.
4. Choose the base that minimizes `git rev-list --count BASE..REV`.
5. Break ties by declaration order, then full ref bytes, then full base oid.

With no common base the bundle is self-contained. With zero distance the delta
is omitted, and the status is still `held_dependent`. An annotated tag is the
exception: its own object is the delta, and git writes no prerequisite for a
delta without commits, so its bundle is cut at the base's parents instead.

### 6. Constructing a bundle

1. Bundles are built in a scratch bare repository with read-only alternates
   and a temporary ref, never touching the source's refs. Plain
   `git bundle create base..oid` refuses an empty bundle, so it is not used.
2. Histor reads the actual bundle heads and prerequisite headers, verifies the
   bundle in a clean repository given only those prerequisites, and keeps the
   accepted bytes unchanged.
3. The repository and object-format identity are kept apart from histor's
   SHA-256 ids.
4. The keep registers the bundle's containment ([§FS-erase.4](requirements.md#4-registered-containment)): one
   `details.contains` row `{container, member}` per distinct blob the bundle
   carries, the member being the SHA-256 of the blob's bytes, so a file
   committed into a held revision is erased by the hash of its content and
   takes every bundle carrying it whole. The rows follow from the bundle, so
   they stay out of the capture identity. A bundle carrying an erased blob is
   refused `erased`, exit 1, checked under the lock
   ([§FS-erase.3](requirements.md#3-rules) item 2): the history must be rewritten before that revision
   is held again.
   [§DF-bundle-containment](docs/decisions/functional/bundle-containment.md#df-bundle-containment-a-held-bundle-registers-its-blobs)

### 7. Branches, stacks, merge styles

| Case | How it is recorded |
|---|---|
| Pull-request observations | Each keeps the base name and oid, head repository, name and oid, title, body, state, and merge style and oid. A retarget appends, never rewrites. |
| Stacks | Superseded upper heads are held before a force-push or deletion, by the same caller rule. |
| Merge queues | Queue and group revisions are distinct observations. |
| Deleted feature branches | They do not break recovery, which uses declared prerequisites. |
| Rebase merge | Landed commits keep their trailers, and the forge observation links them to the pull request. |
| Squash | A retained forge squash observation links the commit to the pull request and its observed work reference. A multi-work pull request lists each work. |
| Merge commit | Parent facts are kept, but membership never attributes edits to the merger. |
| Abandoned work | The gap `no_landing_observed` on a pull request observed `closed`: no landing observed in the retained inventory, unless a pull request of the same work lands ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 7). [§DF-abandoned-work](docs/decisions/functional/abandoned-work.md#df-abandoned-work-a-closed-pull-request-reads-as-no-landing-observed) |

1. Keeping a merged pull request computes its landing in the first enrolled
   checkout of the repository its alias names, when that checkout has the
   merge commit, and records it as the item's `merge_style`:
   - `merge` when the merge commit has two parents: it lands, and so does
     every commit reachable from its second parent and not its first;
   - `rebase` when the pull request's N commits, `git rev-list HEAD ^BASE` of
     its head and base oids, pair in order with the N first-parent commits
     ending at the merge commit, each of those a copy of its pair: a
     non-merge commit that keeps the pair's author line (name, email and
     date) and message byte for byte, as a rebase does, and makes the pair's
     change. It makes it when the two changes have one `git patch-id
     --stable` computed without context lines, or when the copy changes no
     path the pair did not and holds the pair's version of every path the
     pair changed, as a copy the base at merge already made empty does. Each
     copy lands, whatever the base did before the merge;
   - `squash` when the merge commit is one non-merge commit that makes the
     pull request's whole change, from the merge base of its parent and the
     head to the head, by the same two tests: the merge commit lands.

   A merge commit that ends a rebase whose copy makes another change than its
   pair, as a conflict resolved in the rebase leaves it, or that is neither a
   rebase nor a squash of the pull request's commits, has `merge_style`
   `null` and lands alone, as below, never as a `squash`. [§DF-rebase-copies](docs/decisions/functional/rebase-copies.md#df-rebase-copies-a-rebase-merge-is-read-from-its-copies-whatever-its-base-did)

   Without the base oid in the checkout, as a `--from-json` from a gh whose
   `pr view` has no `baseRefOid` gives it, the pull request's commits are
   `git rev-list HEAD ^MERGE`: the head's commits the merge commit does not
   contain. [§DF-landing-without-base](docs/decisions/functional/landing-without-base.md#df-landing-without-base-a-landing-the-checkout-cannot-tell-is-a-gap)

   Without the pull request's commits in the checkout (none, or a head the
   merge commit already contains when the base oid is unknown), or without
   the checkout or its merge commit, `merge_style` is `null` and only the
   merge commit lands; trace then reports the landing of the other commits
   as undetermined ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 7).
   Each `lands` has basis `observed` and locator `pull.json`. [§DF-merge-styles](docs/decisions/functional/merge-styles.md#df-merge-styles-every-commit-a-merged-pull-request-landed-lands-it)

   A merged pull request kept with `merge_style` `null` adds a
   `no_landing_observed` finding to keep's result ([§FS-output.3](requirements.md#3-historresultv1) item 6),
   detail `<target>: <cause>`, naming what was missing: an enrolled checkout
   of its repository, its merge commit in that checkout, its head oid in that
   checkout, with `git fetch <remote> refs/pull/<N>/head` to fetch it, or a
   base oid when its merge commit already contains its head; or, with all of
   them there, the copy that makes another change than the commit it copies,
   or that the merge commit is neither a rebase nor a squash of the pull
   request's N commits. The finding
   withholds no receipt and is never recorded: the record is unchanged, a
   repeat that appends nothing reports it again, and once the checkout has
   what it named a repeat keep appends the complete landing. [§DF-landing-names-the-lack](docs/decisions/functional/landing-names-the-lack.md#df-landing-names-the-lack-keep-names-what-an-undetermined-landing-lacks)
2. A revision's node carries `observed_on`: the full ref names it was
   observed under, sorted and without duplicates. `keep --repo R REF` records
   the ref its target resolves through, as `git rev-parse
   --symbolic-full-name` prints it (none for an oid or an expression); the
   pre-push hook ([§FS-hook.2](requirements.md#2-pre-push)) records the remote refs whose head it keeps; keeping
   a merged pull request records `refs/heads/<base>` for each commit it lands;
   a disposal records `HEAD` and the refs naming each tip it holds
   ([§FS-workspace.2](requirements.md#2-disposal) item 3).
   A name that is not UTF-8 is recorded read as UTF-8, each invalid byte
   sequence replaced by U+FFFD, as git prints it to histor's runner.
   The names are part of a git item's identity, so the same oid observed under
   another ref appends, and trace shows every name its reached records
   observed. A revision kept from a release branch thus reads as observed on
   that branch, with no landing observed on main; anything more about branches
   waits for RM-phase-2. [§DF-observed-refs](docs/decisions/functional/observed-refs.md#df-observed-refs-a-revision-records-the-refs-it-was-observed-under)
3. A pull request's node carries `state` in lowercase, `title`, `base_ref`,
   `head_ref`, `head_oid`, `merge_oid`, `merged_at` and `merge_style`
   (item 1), each as its newest
   reached observation recorded it, `null` when the forge gave none, so a
   trace of the pull request says what it was, from which head it merged and
   when. `merged_at` is the forge's UTC timestamp, kept as given, and `title`
   the forge's title as given. [§DF-pr-node](docs/decisions/functional/pr-node.md#df-pr-node-a-pull-requests-node-says-when-it-merged-and-from-which-head)
   [§DF-pr-title](docs/decisions/functional/pr-title.md#df-pr-title-a-pull-requests-node-names-its-title)

### 8. Links in commits and pull requests

1. Commits carry the trailer `Histor-Work: <W>` from [§FS-hook.1](requirements.md#1-commit-msg).
2. Pull-request descriptions carry the block of [§FS-trace.7](requirements.md#7-the-pr-block).
3. Both carriers are opaque: no scope id, root id or matter name ever appears
   publicly. [§FS-privacy.4](requirements.md#4-public-output)
4. Keeping a revision reads its commit's `Histor-Work:` trailers, as
   `git log -1 --format=%(trailers:key=Histor-Work,valueonly)` prints them,
   and records the revision `part-of` each well-formed work with basis
   `recorded` and locator `Histor-Work`; a malformed value joins nothing. Each
   commit its bundle carries ([§FS-revisions.4](requirements.md#4-bundles) item 5) is read and joined the
   same way, so a rebased branch's commits each reach their work. Only
   a commit the keep holds is read, so trace never reads the source
   repository for a join. [§DF-trailer-joins](docs/decisions/functional/trailer-joins.md#df-trailer-joins-a-held-commits-trailer-joins-it-to-its-work)
5. Keeping a pull request reads the `Histor-Work:` lines of its description's
   block, between the markers of [§FS-trace.7](requirements.md#7-the-pr-block),
   and records the pull request `part-of` each well-formed work with basis
   `observed` and locator `pull.json`, whatever its state; a malformed value,
   or a work id outside the block, joins nothing. A merge commit the
   observation `lands` thereby reaches those works, as the squash row of
   [§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles) requires. [§DF-pr-joins](docs/decisions/functional/pr-joins.md#df-pr-joins-a-kept-pull-requests-block-joins-it-to-its-works)
   A join stands only while the newest observation's block names it and
   something besides the block ties its work to the pull request (item 7).
   It is followed from the pull request to the work only, never from the
   work into the pull request ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 1).
   [§DF-a-block-join-is-entered-from-the-pr](docs/decisions/functional/a-block-join-is-entered-from-the-pr.md#df-a-block-join-is-entered-from-the-pr-a-work-never-reaches-a-pull-request-through-that-pull-requests-block)
6. Keeping a pull request also records each of its commits `part-of` it,
   with basis `observed` and locator `pull.json`: the commit its `headRefOid`
   names, and in the checkout [§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles) item 1 reads, when it has that
   head, every commit `git rev-list HEAD ^BASE` lists for the head and base
   oids, or `^MERGE` for a merged one without the base oid. A query of the
   pull request thereby reaches each commit before any work, and with it
   every work a keep joined the commit to, by its trailer or by `--work`
   ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 1), so a commit another work made is never left out of
   the answer about the pull request that carries it. When the keep cannot
   list them, because no checkout of the repository is enrolled, the forge
   names no head oid, the checkout lacks the head, or it has neither the
   base oid nor the merge commit, only the head commit is related, the item
   records `commits_undetermined`, a detail naming what was lacking and the
   step that lists them, its identity includes that detail so a keep after
   the checkout gained it appends, and keep adds a `commits_undetermined`
   finding to its result ([§FS-output.3](requirements.md#3-historresultv1) item 6), detail `<target>: <cause>`.
   [§DF-unlisted-commits-are-a-gap](docs/decisions/functional/unlisted-commits-are-a-gap.md#df-unlisted-commits-are-a-gap-a-pull-request-whose-commits-the-keep-could-not-list-is-a-gap-and-its-last-listing-stands)
   The relation is followed
   from the pull request to the commit only, never from a commit into a pull
   request it is part of ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 1).
   [§DF-pr-commits-are-part-of-it](docs/decisions/functional/pr-commits-are-part-of-it.md#df-pr-commits-are-part-of-it-a-pull-requests-commits-are-part-of-it-so-its-answer-names-every-work-behind-them)
7. A pull request's observed relations are its newest observation's: the
   `part-of` relations a record observing the pull request holds with basis
   `observed` and locator `pull.json`, its block's joins and its commits
   (items 5-6), count only when the newest record of the cut that observes
   the pull request holds them too. A later observation whose block drops a
   line, or whose head moved, thereby takes the older join away; a declared
   `--work` join stays. A line of the newest block joins its work only when
   the scope has recorded the work ([§FS-link](requirements.md#fs-link-declare-a-missing-association) item 2) and
   something besides the block ties the work to the pull request: a declared
   join, or a commit `part-of` both. A line that fails joins nothing: trace
   reports it as the gap `claim_unrecognized`, with the pull request as
   subject and the work and the reason as detail, and the block of
   [§FS-trace.7](requirements.md#7-the-pr-block) does not print the work, so splicing that block and keeping
   the pull request again clears the gap. An edited description can
   therefore never add a work to a pull request, or keep one there, that
   nothing else ties to it. [§DF-pr-works-follow-the-newest-observation](docs/decisions/functional/pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one)
   When the newest observation records `commits_undetermined` (item 6), the
   commits of the newest observation that listed them count beside its own,
   and trace reports the gap `commits_undetermined` on the pull request, so a
   keep that could not list the commits never takes a work out of the answer
   and the answer is not complete until a keep lists them.
   [§DF-unlisted-commits-are-a-gap](docs/decisions/functional/unlisted-commits-are-a-gap.md#df-unlisted-commits-are-a-gap-a-pull-request-whose-commits-the-keep-could-not-list-is-a-gap-and-its-last-listing-stands)

## FS-workspace: a workspace is deleted only after its custody

### 1. What a rhei root keeps

Through an explicit, extensible inventory, histor keeps the authored and
produced record of a root:

1. the plan, tasks and machine;
2. the plan's scripts;
3. `.ephor/<root>/` lay records;
4. results, exports and briefs;
5. transitions and accounting;
6. captures and logs;
7. the snapshot generations the accounting names;
8. task-declared outputs;
9. native run archives.

It omits build output, locks, rendered dashboards, repro scratch and special
files ([§FS-objects.3](requirements.md#3-omissions)), each with a stated reason in `omitted`. Observed revisions are each kept, never one
final overwrite. A directory the walk finds empty is kept as a `directory`
entry. [§DF-git-modes](docs/decisions/functional/git-modes.md#df-git-modes-file-modes-follow-git-and-an-empty-directory-is-an-entry)

A rhei root is a directory that directly holds a `*.rhei.md` plan, found
under an origin's plan roots at any depth; the search stops only at a root,
which it does not enter, and follows no symbolic link. It enters every other
directory whatever its name, a hidden one such as `.agents` or one named
`runtime`, `target` or `node_modules` included, so `keep --all`, a disposal
and its ownership check ([§FS-workspace.2](requirements.md#2-disposal) item 2) find every root a keep of
the root by path holds; an origin's `exclude` patterns leave a root out.
Its id is 32
hex digits derived from the origin id and the root directory's own identity
on disk, so a new root at a reused path is a new root, and a renamed root
keeps its id. [§DF-root-identity](docs/decisions/functional/root-identity.md#df-root-identity-a-rhei-root-is-its-directory-not-its-path)

A directory holding a plan outside every plan root is no root: the search
enters it, and its files are ordinary files whose custody git decides.

A root that is a directory member of a Panta project, one holding
`index.rhei.md` whose parent directory holds `index.panta.md`, has rhei
record part of its runs in the project's `runtime/`, outside the root. Its
capture also holds, from there, the records of its own tasks, each under the
tree prefix `.panta/` at its path in the project: every start record
`runtime/evidence/runs/<run-id>/<key>.start.json` whose `task_id` names one
of the root's tasks, and so every start record of the root's own
invocations; every object `runtime/evidence/objects/sha256/<64 hex>` such a
record names as a stored copy (the `sha256` of its `prompt` or `config`
stored `original`, the `stored_sha256` of one stored `redacted`); and every
spawn record `runtime/spawns/<name>.json` whose `task` names one of the
root's tasks. A task is the root's when its id up to its first `.` is the
root directory's name, the id rhei gives a directory member and prefixes
each of its tasks with. A record that is not a JSON object naming such a
task is not the root's, and nothing else of the project is held, so another
member's records never enter the capture. The project's records are reached
as the walk reaches a root's, through no symbolic link: a link at
`runtime`, `runtime/evidence`, `runtime/evidence/runs`,
`runtime/evidence/objects`, `runtime/evidence/objects/sha256`,
`runtime/spawns` or a run directory is not followed, and nothing beneath it
is held; a `runtime/spawns` that is there but that histor cannot list
through real directories is named in `omitted` at `.panta/runtime/spawns`
with reason `unlisted` ([§FS-sources.5](requirements.md#5-prompts) item 3). A record is left out for the reason a root's own file at that path
would be, a secrets file's name among them ([§FS-privacy.3](requirements.md#3-what-histor-never-takes)), and named in
`omitted` at its `.panta/` path. The root's id and selector do not change.
Its own top-level `.panta`, when its walk lists one, is omitted with reason
`reserved`; a root with none names no such omission.
[§DF-member-evidence-from-the-project](docs/decisions/functional/member-evidence-from-the-project.md#df-member-evidence-from-the-project-a-panta-member-holds-its-own-records-from-its-projects-runtime)

### 2. Disposal

`histor keep --dispose DIR [--work W] [--require-held|--allow-loss REASON]`
captures the whole boundary and deletes nothing. DIR names a directory: a
path that resolves to anything else, a file included, is `usage`, exit 2,
before any scope is resolved. [§DF-dispose-takes-a-directory](docs/decisions/functional/dispose-takes-a-directory.md#df-dispose-takes-a-directory-a-disposal-refuses-a-path-that-is-not-a-directory)
`--work W` associates the work
exactly as for a target ([§FS-keep.3](requirements.md#3-roles-and-options) item 5): every item of the disposal is `part-of`
W, so trace and restore of W reach the held files, HEAD's commits and the
contained roots. Nothing else joins a work to a disposal: the worktree a bind
records is a path, and a path names no work. [§DF-dispose-takes-work](docs/decisions/functional/dispose-takes-work.md#df-dispose-takes-work-a-disposal-names-its-work-by---work-never-by-its-path)
A held disposal observes its workspace: the workspace item carries a
`workspace` coverage row in state `present` with its `workspace:` target as
subject, as a contained root's capture carries one for the root, so trace of W
grades the required source `workspace` on what the disposal held whether or not
the worktree holds a rhei root ([§FS-trace.9](requirements.md#9-what-the-walk-reads) item 6). A file the disposal lost is
the `loss` record's gap, not the row's. [§DF-dispose-covers-workspace](docs/decisions/functional/dispose-covers-workspace.md#df-dispose-covers-workspace-a-held-disposal-covers-the-workspace-source)

1. It captures every contained root, every authorized uncommitted file (path,
   git's mode ([§FS-objects.2](requirements.md#2-trees) item 3) and bytes, with no invented git oid) and every required shared
   snapshot or output. Git decides what is authored: a tracked or untracked,
   not ignored file is captured whatever its directory or name. Only an
   ignored path in a cache directory (`target`, `node_modules`, `build`,
   `dist` and the like) goes in as a `rebuildable-cache` omission; other
   ignored files are captured. Outside a git worktree a cache directory is
   known by its name alone. A secrets file ([§FS-privacy.3](requirements.md#3-what-histor-never-takes))
   goes in as a `secret` omission. [§DF-git-decides-authored](docs/decisions/functional/git-decides-authored.md#df-git-decides-authored-git-decides-what-a-disposal-holds)
   A boundary below its worktree's top level (item 3) is named to git by its
   own path taken literally, whatever its name holds, a leading `:`, a glob
   character or bytes that are not UTF-8, and no pathspec variable of the
   caller's environment, `GIT_LITERAL_PATHSPECS`, `GIT_GLOB_PATHSPECS`,
   `GIT_NOGLOB_PATHSPECS` or `GIT_ICASE_PATHSPECS`, changes what it matches:
   git lists the boundary's own files, never a sibling's in their place.
   A skip-worktree or assume-unchanged bit decides nothing: git status never
   reads such a file, so the disposal compares its mode and bytes on disk with
   the index entry and holds it when they differ. An assume-unchanged file
   gone from disk is a deletion; a skip-worktree file absent from disk lies
   outside a sparse checkout and is none. [§DF-dispose-reads-flagged-files](docs/decisions/functional/dispose-reads-flagged-files.md#df-dispose-reads-flagged-files-a-disposal-reads-the-files-git-is-told-not-to)
   Git lists no special file, so the disposal searches the boundary's
   directories, outside `.git`, contained roots and omitted paths, and each
   one it meets, in a tracked, untracked or ignored directory, goes in as a
   `special-file` omission ([§FS-objects.3](requirements.md#3-omissions)): the removal deletes it, and the
   caller's check finds it in `omitted`. [§DF-dispose-omits-special-files](docs/decisions/functional/dispose-omits-special-files.md#df-dispose-omits-special-files-a-disposal-omits-every-special-file-in-its-boundary)
   A directory the boundary holds empty, which git lists as neither
   untracked nor ignored, is held as a `directory` entry as in a root, unless
   an omission covers it. [§DF-git-modes](docs/decisions/functional/git-modes.md#df-git-modes-file-modes-follow-git-and-an-empty-directory-is-an-entry)
   A tracked file the worktree deleted, staged or not, is recorded on the
   workspace item as a `deleted` path row (`{path}`, or `{path_b64}`), so the
   disposed state is `head`'s tree at the boundary's `prefix` (item 3) minus
   the deleted paths plus the held files, both relative to the boundary; a
   path HEAD lacks is no deletion. A path is read as git reads it, never
   through a symbolic link: a tracked file whose directory the worktree
   replaced by a link, as a directory moved and linked back, is deleted
   however the link resolves, and the link is held as itself, never the files
   it reaches, so no tree holds a link and a file beneath it. The deletions
   belong to the item's identity and to the inventory item 2 checks. [§DF-dispose-records-deletions](docs/decisions/functional/dispose-records-deletions.md#df-dispose-records-deletions-a-disposal-records-the-tracked-files-the-worktree-deleted)
2. Unknown ownership refuses without copying a byte. A nested repository,
   a directory in the boundary holding `.git`, a directory or the file a
   submodule or linked worktree points through, is unknown ownership whether
   git lists it untracked, ignored or as a submodule's gitlink, or never as a
   repository, as in a directory that also holds tracked files, where git
   lists the nested files as the worktree's own, or no git surrounds the
   boundary: the disposal finds each `.git` other than the worktree's own in
   the directories it searches (item 1). Its commits are not the worktree's, and holding
   its files without them would answer held for a loss. A linked worktree
   whose own git directory holds `modules/`, its submodules' repositories,
   refuses alike, as `git worktree remove` does: the removal deletes them.
   Only a nested repository inside a `rebuildable-cache` omission or a
   contained root is left to that rule. Neither declaring the nested
   repository nor `--allow-loss` changes the refusal: a disposal holds one
   repository's commits, and a loss is of bytes that cannot be read. The
   detail names the way out: dispose the nested repository on its own
   (`histor keep --dispose` on it) or push its commits, then remove it; for a
   submodule, push its commits, then deinitialize it and remove its
   repository from `modules/`. Only a declaration owns a repository
   ([§FS-scope-file.5](requirements.md#5-ownership) item 1), so the disposal on its own is `ownership_unknown`
   until a `[repositories.*]` block's `paths` names it, and the detail says
   so: the way out works as written once followed in full.
   [§DF-dispose-refuses-nested-repositories](docs/decisions/functional/dispose-refuses-nested-repositories.md#df-dispose-refuses-nested-repositories-a-disposal-refuses-a-nested-repository)
   Mixed ownership refuses alike, since a disposal is one record in one
   scope's vault ([§FS-privacy.2](requirements.md#2-ownership-and-isolation)): when another authorized scope enrolls a
   contained root and the disposing scope does not, the disposal refuses with
   `scope_forbidden`, exit 2, whether `--scope` named the scope or it was
   resolved. Its detail names each such root and the scopes that enroll it,
   and its candidates stay empty, since no `--scope` holds the whole
   boundary. The way out is to dispose that root under its owner and remove
   it. A root inside one the disposing scope enrolls follows that root.
   [§DF-dispose-refuses-mixed-ownership](docs/decisions/functional/dispose-refuses-mixed-ownership.md#df-dispose-refuses-mixed-ownership-a-disposal-refuses-what-another-scope-enrolls)
   A required file whose
   path, mode or bytes changed between the inventory and the receipt, a
   repeat's included, refuses with `inventory_changed`; missing bytes or a
   full disk also refuse. Each is exit 1, and the files stay. A path that
   appears in the boundary counts as a changed path. The last check reads
   the bytes again and then lists the boundary again, so a path that appears,
   or a file written or replaced (its size, times or inode differ from
   before its last read), while the bytes are read is still seen before the
   receipt. The refusal's detail names the first changed entry in sorted
   order and how it changed, so the writer that was not excluded can be
   found: a file's path on disk with `bytes`, `mode`, `written` (its lstat
   moved after its last read), `appeared` or `vanished`, a held tip that
   appeared or vanished, or `HEAD` with what it was and is.
   [§DF-dispose-lists-after-reading](docs/decisions/functional/dispose-lists-after-reading.md#df-dispose-lists-after-reading-a-disposal-lists-its-boundary-after-its-last-read)
3. In a git worktree it records HEAD's full oid, the base the uncommitted
   files apply to, as the workspace item's `head` (`null` on an unborn branch
   or outside git), and where the boundary sits in that commit's tree as its
   `prefix`, as `git rev-parse --show-prefix` prints it: empty at the
   worktree's top level, else the directory ending in `/`, `prefix_b64` when
   it is not UTF-8, `null` outside git. The held files and deleted paths are
   relative to the boundary, so a deletion below the top never names the
   top's file of the same name; the prefix is part of the item's identity.
   [§DF-dispose-records-prefix](docs/decisions/functional/dispose-records-prefix.md#df-dispose-records-prefix-a-disposal-records-where-its-boundary-sits-in-head) Each HEAD or local-branch tip that no remote-tracking ref
   and no custodian ref of the repository reaches is held, in the same record,
   as a `produced` revision ([§FS-revisions](requirements.md#fs-revisions-reviewed-produced-and-superseded-code-is-held)), so a commit only HEAD or a
   local branch keeps survives the removal. Each held tip records as its
   `observed_on` ([§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles) item 2) `HEAD` when it is the worktree's HEAD
   and every ref whose commit it is, so trace of the workspace names the
   held commit its files apply to and the branch each tip was after the
   worktree and the branch are gone; a commit held only through a reflog
   entry or another worktree's HEAD records no name.
   [§DF-dispose-observes-refs](docs/decisions/functional/dispose-observes-refs.md#df-dispose-observes-refs-a-disposal-records-the-refs-each-held-tip-was-read-under)
   A disposal names its `head` whether or not it holds it. A `head` that a
   remote-tracking or custodian ref keeps is no tip above, so the record
   holds no revision for it, and the workspace item records as that commit's
   `observed_on` `HEAD` and every ref whose commit it is, part of the item's
   identity: trace of the workspace or of the disposal's record lists the
   commit as a revision node with those names, so the reader sees that the
   files apply to a base the vault does not hold and which ref kept it, and
   a restore that reaches no record holding it carries its `code_unheld` gap
   ([§FS-restore.5](requirements.md#5-missing-bytes)). The receipt is unchanged: such a ref is no custodian
   ([§FS-revisions.4](requirements.md#4-bundles) item 2), so no dependency row names it. A named,
   unheld `head` does not reach the disposal: the base may be anyone's
   commit, and trace of it answers as before.
   [§DF-dispose-names-unheld-head](docs/decisions/functional/dispose-names-unheld-head.md#df-dispose-names-unheld-head-a-disposal-names-a-head-it-does-not-hold) A boundary holding the
   repository's own git directory, its main checkout, deletes the repository
   with it: that `.git` is the worktree's repository, not a nested one (item
   2), and every commit git still reaches only there, from any other ref (a
   tag, `refs/stash`), any worktree's HEAD or any reflog entry, that no
   remote-tracking ref, no custodian ref and no tip above reaches is held
   alike, one `produced` revision for each of the fewest such commits that
   reach them all. A tip whose objects are missing refuses like missing
   bytes. [§DF-dispose-holds-own-repository](docs/decisions/functional/dispose-holds-own-repository.md#df-dispose-holds-own-repository-disposing-a-main-checkout-holds-what-only-its-git-directory-keeps) [§DF-dispose-holds-head](docs/decisions/functional/dispose-holds-head.md#df-dispose-holds-head-a-disposal-holds-the-commits-only-head-or-a-local-branch-keeps)

The caller's sequence:

1. Exclude every writer from the worktree.
2. Run `histor keep --dispose "$WT" --require-held --json > "$RECEIPT_FILE"`,
   with the receipt file outside the boundary, adding `--work "$W"` when a
   work was begun in the worktree.
3. Check the receipt against the unchanged inventory: every path is either
   held, in the tree of the receipt's items with its mode and hash, or in the
   receipt's `omitted` with its reason ([§FS-output.3](requirements.md#3-historresultv1) item 7).
4. Remove the tree with `git -C "$MAIN" worktree remove --force "$WT"`, or,
   for a main checkout, which git never removes as a worktree, delete it.
5. Release the exclusion.

The exclusion is held from before the inventory through removal. Process
enumeration or an unfenced second scan is not exclusion, and force never
replaces the checks.

### 3. Loss

`--allow-loss REASON` returns a durable `loss` record, status `loss` and
`receipt: null`, exit 0. It cannot be combined with `--require-held`, and its
REASON is never empty or only whitespace (exit 2, [§FS-keep.3](requirements.md#3-roles-and-options)). Failing
to persist the loss is exit 1 with `loss_write_failed`. Trace reaches the
record through a lost item's target or through its works and reports each lost
item as a `loss` gap with the reason, so the answer is `partial`
([§FS-trace.9](requirements.md#9-what-the-walk-reads)). [§DF-loss-is-a-gap](docs/decisions/functional/loss-is-a-gap.md#df-loss-is-a-gap-a-recorded-loss-stays-a-gap-in-every-answer-that-reaches-it)

Loss is per file. A file of a root or a boundary whose bytes cannot be read,
gone or unreadable, or cannot be held because they are an erased object
([§FS-erase.3](requirements.md#3-rules)), with code `erased`, is lost alone: the record still holds every other byte,
the target's item is `loss` and lists `{path, code, detail}` under `loss`,
and the path is in `omitted` with reason `loss`. Without `--allow-loss` the
same file refuses the call, exit 1. A directory whose entries cannot be
listed is lost the same way, as its own path, since its files cannot be
named: it is never a `directory` entry, and a tracked path under it is no
deletion ([§FS-workspace.2](requirements.md#2-disposal) item 1). [§DF-unlisted-directory-is-lost](docs/decisions/functional/unlisted-directory-is-lost.md#df-unlisted-directory-is-lost-a-directory-whose-entries-cannot-be-listed-is-lost-never-held-empty)

A keep of a rhei root is the exception for what is gone. A file or
directory of the root that its directory listed but that is no longer there
when histor reads it, at the walk or when it is staged under the lock, as a
live run's renamed or removed temporary file is, is no loss and refuses
nothing: it is held nowhere, named in `omitted` with reason `vanished`, and
the call holds the rest. A file the record's rows are read from is the
exception to that: a `*.rhei.md` plan at the root's top, an invocation
record, and a start record an invocation record of the walk names, an
evidence object named by its 64 lowercase hex digits or a spawn record, the
root's own or a Panta member's under `.panta/`, that is gone when it is
staged refuses with `inventory_changed`, so a record never states a row
from bytes it does not hold and a root removed under the keep is never a
receipt; one gone at the walk is simply not read, and the rows are read
from what the walk found. An object's temporary name, which rhei renames to
the hash once it is written, and the start record of a spawn that never
started, which rhei deletes and no invocation record names, are no such
file. A file of the root that is there but cannot be read
is still lost, and a disposal, its roots included, a session and an
archive stay strict: what vanishes from them refuses as above.
[§DF-vanished-root-file-is-omitted](docs/decisions/functional/vanished-root-file-is-omitted.md#df-vanished-root-file-is-omitted-a-rhei-roots-file-gone-before-it-is-read-is-omitted-not-lost)

### 4. Strict custody

Only revision capture may follow `on_failure = "warn"` ([§FS-keep.5](requirements.md#5-strictness)).
Workspace, session, archive and disposal custody are always strict, except
that `keep --all` reports a session it cannot locate as unheld ([§FS-keep.7](requirements.md#7-reconciling-a-scope)).

### 5. Retirement

Retirement moves a plan and deletes nothing, so it is ungated in phase 1.
[§DF-retirement-in-phase-2](docs/decisions/functional/retirement-in-phase-2.md#df-retirement-in-phase-2-retirement-archive-intake-waits-for-phase-2)

1. **Gap.** A retired plan whose later edits histor never held shows the gap
   `retired_plan_unindexed_phase1` in trace, with ephor's ledger entry as
   evidence.
2. **Recovery.** Edits held earlier still restore. Edits made after the last
   capture stay in ephor's archive, and an owner captures them with an
   ordinary `histor keep` of the enrolled archived root.
3. **No automatic archive deletion.** Nothing in phase 1 deletes ephor's
   archive automatically; any future automatic deletion calls `keep --dispose`
   first.
4. **Ephor's own guards.** Hand-typed reset and gc paths remain a documented
   gap; the phase-1 acceptance asserts that no automatic caller of them exists.

## FS-sources: any one source is enough

### 1. What each source can establish

| Sources | What the answer can establish |
|---|---|
| Agent logs only | With a `Histor-Work:` trailer ([§FS-revisions.8](requirements.md#8-links-in-commits-and-pull-requests) item 4) or a `begin` binding, the work association, once the commit is held: `keep --all` holds every commit that carries a work the scope holds ([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 1). Without one, the code reaches no work: `no_record` when nothing held matches it, `partial` with `work_unknown` when something does, and an overlapping session is only a candidate. Phase 1 keeps no arbitrary interactive transcript, so a profile that requires session bytes is `partial`. |
| rhei only | Runs, tasks, reviews and accounting; recorded prompts and configs; native evidence; and accounting-named session bytes. It never invents interactive events or per-hunk edits. |
| Both | The union. |
| + forge | Observed pull-request facts: base name and oid, head repository, name and oid, body, state, merge style and landing. |
| + ephor | Matter identity, and retirement facts from ephor's ledger. |
| + akoe | Account-scoped send operations, after confinement. |

A rhei root's held records establish its runs: each `run_id` its accounting
invocation records name, the `id` of `runtime/run.json`, and the run id each
history report `runtime/run-reports/<timestamp>-<run-id>.md` names (its file
name's stem after the last `-`), is a `run` node `part-of` the root, basis
`recorded`, with the naming record (its first invocation record, else
`runtime/run.json`, else its first run report by path) as evidence, so a run
whose other records are gone is still shown. [§DF-runs-from-run-reports](docs/decisions/functional/runs-from-run-reports.md#df-runs-from-run-reports-a-run-named-only-by-its-run-report-is-still-a-run)
A run's tasks are the
run node's `tasks` attribute, the sorted `task_id`s its invocation records
name; a task is no node of its own. Each accounting-named session is also
`part-of` the run its invocation record names. [§DF-runs-from-accounting](docs/decisions/functional/runs-from-accounting.md#df-runs-from-accounting-a-root-establishes-its-runs-and-their-tasks-as-run-attributes)
A session's tasks are the session node's `tasks` attribute, the sorted
`task_id`s of the root's held invocation records that name it, left out
when they name none, so an answer says which session ran a task.
[§DF-session-names-its-tasks](docs/decisions/functional/session-names-its-tasks.md#df-session-names-its-tasks-a-session-names-the-tasks-it-ran-and-a-model-row-its-sessions-in-text)
Only the root of the session's naming record ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)) records them,
so a session several roots name takes its tasks from the root it is
`part-of`, whichever capture is newer.
[§DF-session-tasks-from-naming-root](docs/decisions/functional/session-tasks-from-naming-root.md#df-session-tasks-from-naming-root-a-session-takes-its-tasks-from-the-root-it-is-part-of)
An empty `run_id`, `task_id`, `id`, `cli_session.id`, `agent_family` or
`agent` names nothing, as an absent one does, so no selector histor prints has
an empty component ([§FS-identifiers.2](requirements.md#2-parsing)). [§DF-empty-id-names-none](docs/decisions/functional/empty-id-names-none.md#df-empty-id-names-none-an-empty-id-in-a-rhei-record-names-nothing)
An invocation record that is not a JSON object establishes no run, task,
session or model row; it is reported instead ([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 4, [§FS-sources.5](requirements.md#5-prompts)
item 3). [§DF-unreadable-invocation-is-reported](docs/decisions/functional/unreadable-invocation-is-reported.md#df-unreadable-invocation-is-reported-an-invocation-record-histor-cannot-read-is-reported-never-skipped)
A root's invocation and start records are read as its walk holds them
([§FS-workspace.1](requirements.md#1-what-a-rhei-root-keeps)), through no symbolic link, whichever of histor's sources reads
them: a record standing as a link is held as that link, which is no JSON
object, and one that is neither a regular file nor a link, as a FIFO, is a
`special-file` omission and is never opened. Neither names a session, and
neither can hold a keep up, as a transcript that is not a regular file
cannot ([§DF-special-transcript-is-not-opened](docs/decisions/functional/special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened)).
[§DF-record-read-as-held](docs/decisions/functional/record-read-as-held.md#df-record-read-as-held-a-roots-record-names-what-its-held-bytes-name)
An agent spawn the root's own spawn records under `runtime/spawns/`, or a
Panta member's under `.panta/runtime/spawns/` ([§FS-workspace.1](requirements.md#1-what-a-rhei-root-keeps)), show ran,
but that no invocation record answers, adds no task to the run; it is a
named `accounting` gap instead ([§FS-sources.5](requirements.md#5-prompts) item 3). [§DF-uncovered-agent-task-is-a-gap](docs/decisions/functional/uncovered-agent-task-is-a-gap.md#df-uncovered-agent-task-is-a-gap-an-agent-task-no-invocation-record-covers-is-a-named-accounting-gap)

The same invocation records establish the root's model rows ([§FS-trace.5](requirements.md#5-json)),
one per distinct (run, `state`, `model`, harness), the harness named as for a
session ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)) and a missing field `null`: `subject` is the run the
records name, or the root when they name none, so a row says what it counts
and a run's row counts that run's records alone; `role` is the `state`,
`source_unit` is `invocation`, `invocations` counts the records,
`known_micro_usd` sums `pricing.amount_micro` over the records whose
`pricing.status` is `priced` in `currency` `USD` (`null` when none is), and
`unknown_count` counts the others. `transcripts` lists the sessions the
records name, `prompts` is empty, and the evidence is the row's first record
by path. A newer capture of the root replaces an older one's rows, so
cumulative spend is never counted twice ([§FS-coverage.6](requirements.md#6-models-and-cost)), unless it holds
other bytes at an invocation record path an older reached capture of the
root holds: rhei writes each record once, so the first bytes held are the
record. Trace then reports a `record_rewritten` gap with the root as
`subject`, the path and the record that first held it in its `detail`, and
the rewriting record and object as its evidence, and keeps the rows of the
root's newest capture before the first that rewrote one, so a rewritten
model or session never enters the answer or the PR block.
[§DF-held-record-is-not-rewritten](docs/decisions/functional/held-record-is-not-rewritten.md#df-held-record-is-not-rewritten-an-invocation-record-held-with-other-bytes-before-is-a-conflict-and-the-first-bytes-stay-its-rows)
rhei also never moves or removes a record, and names each with a file
name it never reuses, so a later capture of the root that no longer holds
a path an older one held, or that holds at a path no older capture held a
record whose `invocation_id` an older capture held at another path, rewrote
it in the same way: the same gap names the path that is gone, or the path
and the invocation, and the root's rows stay those before it.
[§DF-held-record-is-not-moved](docs/decisions/functional/held-record-is-not-moved.md#df-held-record-is-not-moved-an-invocation-record-gone-from-its-path-or-held-again-at-another-is-a-conflict)
[§DF-models-from-accounting](docs/decisions/functional/models-from-accounting.md#df-models-from-accounting-a-roots-invocation-records-are-its-model-rows)
[§DF-model-row-names-its-run](docs/decisions/functional/model-row-names-its-run.md#df-model-row-names-its-run-a-model-row-names-the-run-or-root-it-counts)
Where the held sessions show another model served them, trace names it
([§FS-sources.8](requirements.md#8-served-models)).

### 2. Joining

Sources are joined by retained producer keys, never by time or working
directory. Invocation accounting and cumulative session usage are not counted
twice.

### 3. Sessions in phase 1

Phase 1 holds whole, accounting-named, authorized session blobs only
(`sessions = "accounting"`). No arbitrary interactive transcript is taken.
The one other session held is one a keep names with the work it belongs to
([§FS-keep.2](requirements.md#2-targets) item 2), and no enrolled root's accounting names: an unrecorded
session. It is located by the scope's locators for its harness by its native
id and chosen among the candidates by their bytes alone, as it has no start
record; it is held as any session below, `part-of` its work and nothing else,
its item marked `unrecorded` `true`, and graded by `accounting-transcripts`
as any session is. [§DF-unrecorded-session-is-kept-for-its-work](docs/decisions/functional/unrecorded-session-is-kept-for-its-work.md#df-unrecorded-session-is-kept-for-its-work-a-session-no-accounting-names-is-kept-when-a-keep-names-its-work-and-answers-for-it-as-unrecorded)
A session's `<harness>` is its invocation record's `agent_family`, or its
`agent` when the record names no family; the agent slot a family runs under
never names a session. [§DF-session-harness-is-the-family](docs/decisions/functional/session-harness-is-the-family.md#df-session-harness-is-the-family-a-session-is-named-by-its-harness-family-not-its-agent-slot)
A session's transcript is the file its invocation record's
`cli_session.store_path` names; a record naming none locates it through the
scope's locators for its harness by its native id ([§FS-scope-file.3](requirements.md#3-keys) item 4).
[§DF-sessions-located-by-id](docs/decisions/functional/sessions-located-by-id.md#df-sessions-located-by-id-a-session-without-a-transcript-path-is-located-by-its-native-id)
When the locators find several files that name the session (below), copies
of one transcript, each the same bytes or a prefix of the longest, are that
transcript, and the longest is held: it holds every byte any copy does, as
a harness that moves a session to another account copies the transcript and
goes on writing it there. Copies that diverged are narrowed by the start
record of the session's naming invocation, the `*.start.json` under the
root's, or its Panta project's, `runtime/evidence/runs/` whose
`invocation_id` is the record's and that is the record's own, an agent's of
its `task_id` and `state` ([§FS-sources.5](requirements.md#5-prompts) item 3): to those under the store directory its
argument list sets for the harness as an assignment of an `env` wrapper,
the absolute path an argument after a leading `env` and before its command
gives (`CLAUDE_CONFIG_DIR` for `claude-code`, `CODEX_HOME` for `codex`;
an assignment inside a shell's command string is the shell's to expand and
sets none), and, for `claude-code`, in the project directory its `cwd`
names, as recorded or resolved, each byte of `cwd` that is not an ASCII
letter or digit a `-`. When those are not one
transcript, the session is `unheld` as below, reason `its transcript is
ambiguous: files with different bytes name its session id and its start
record decides none of them`, with the files that name it as its `paths`;
no copy is held as the session's.
[§DF-transcript-chosen-by-its-start-record](docs/decisions/functional/transcript-chosen-by-its-start-record.md#df-transcript-chosen-by-its-start-record-among-copies-of-a-transcript-the-sessions-own-is-held-or-none)
The one transcript found, a lone file that names the session, whether its
record names the path or a locator finds it, or the longest of prefix
copies, is none of the session's when that start record rules it out: a
lone file under another
store than the one it sets, or any of them in a `claude-code` project
directory, a directory under one named `projects`, other than its `cwd`'s.
The session is then `unheld` as below, reason `its transcript is outside
the store or project directory its start record names`, with that file as
its `paths`. A file outside that layout is not ruled out by the project,
and with no start record nothing is.
[§DF-transcript-inside-its-start-record](docs/decisions/functional/transcript-inside-its-start-record.md#df-transcript-inside-its-start-record-a-transcript-its-start-record-rules-out-is-none-of-the-sessions)
A session is its transcript and, when one stands beside the transcript's
path, the directory named by the transcript's file name without its
extension, where a harness keeps subagent transcripts and offloaded tool
results. The whole session is held: the transcript at `<harness>/<file name>`
and every regular file of that tree at `<harness>/<directory name>/<path>`,
each a `transcript` entry. A secrets file in the tree is a `secret` omission;
a symlink or other entry that is neither a regular file nor a directory is a
`special-file` omission, never followed, and so is a symlink or special file
standing where the directory would, at `<harness>/<directory name>`.
[§DF-whole-session](docs/decisions/functional/whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it)
A Claude Code session's subagents are held this way, as part of their
session: each subagent's transcript and `.meta.json` under
`<directory name>/subagents/`, a workflow's under
`subagents/workflows/<workflow>/`. A subagent is no session of its own, and
a transcript whose turns ran a subagent while no directory stands beside it
is no gap, since a harness may keep a subagent's turns in the transcript
itself. [§DF-subagent-is-part-of-its-session](docs/decisions/functional/subagent-is-part-of-its-session.md#df-subagent-is-part-of-its-session-a-subagents-transcript-is-held-as-part-of-its-session)
A file of the tree that cannot be read, or a directory of it that cannot be
listed, is held nowhere and named in `omitted` with reason `unreadable`; the
session is still held, with every other file, and its
`accounting-transcripts` row is a `gap` with reason `N of M files beside its
transcript cannot be read: P1, P2`, M counting those and the files of the
tree it holds, and P1, P2 their paths under the session, such as
`claude-code/<directory name>/subagents/<file>`, sorted. The keep reports a
`bytes_missing` finding naming each, so the receipt is `null` ([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 4). A transcript that cannot be read
still refuses, as below. [§DF-unreadable-session-file-is-a-gap](docs/decisions/functional/unreadable-session-file-is-a-gap.md#df-unreadable-session-file-is-a-gap-a-session-file-histor-cannot-read-is-a-gap-of-its-session)
A subagent the session's directory shows but histor does not hold makes the
`accounting-transcripts` row a `gap` too. In a Claude Code session, a
`<name>.meta.json` under `subagents/`, at any depth, with nothing standing at
`<name>.jsonl` beside it is a subagent without a transcript, reason
`N subagents without a transcript: S1, S2`, each S its path under
`subagents/` without `.meta.json`. A symlink or special file standing at
`subagents/` or anywhere in its tree, or, in a session of any harness, where
the session's directory would, is not followed, reason `N links or special
files where its subagents would be kept, not followed: P1, P2`, their paths
under the session. Names are sorted, and a noun is singular when N is 1.
File names alone decide, so no turn is read ([§FS-sources.4](requirements.md#4-decoding-is-not-histors)). One session's
reasons join with `; `, unreadable files first, then subagents without a
transcript, then links. These reasons are part of the session's inventory
([§FS-append.3](requirements.md#3-idempotency)), so a session held `present` before histor graded its
subagents is captured anew by the next keep. They report no finding and the
receipt stands: no bytes histor could fetch are missing. A transcript with no
directory beside it stays no gap, as above.
[§DF-subagent-is-part-of-its-session](docs/decisions/functional/subagent-is-part-of-its-session.md#df-subagent-is-part-of-its-session-a-subagents-transcript-is-held-as-part-of-its-session)
Only an absolute `store_path` names a transcript. A relative one is never
joined to the working directory or to any other base ([§FS-sources.2](requirements.md#2-joining)): the
record names no transcript path, so the same scope holds the same bytes from
every directory. [§DF-relative-store-path-names-none](docs/decisions/functional/relative-store-path-names-none.md#df-relative-store-path-names-none-a-relative-transcript-path-names-no-transcript)
A located transcript whose file name, as named or as its symlinks resolve, is
a secrets file ([§FS-privacy.3](requirements.md#3-what-histor-never-takes)) is never read: the session is `unheld`, with
its transcript path `<harness>/<file name>` as a `secret` omission
([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 4).
[§DF-secret-transcript-is-not-taken](docs/decisions/functional/secret-transcript-is-not-taken.md#df-secret-transcript-is-not-taken-a-transcript-that-is-a-secrets-file-is-never-taken)
A located transcript that, as its symlinks resolve, is not a regular file
(a directory, a FIFO, a socket, a device) is never opened: the session is
`unheld`, with its transcript path `<harness>/<file name>` as a
`special-file` omission, as an entry of its tree would be.
[§DF-special-transcript-is-not-opened](docs/decisions/functional/special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened)
One that resolves to a regular file through a symbolic link is held with
the bytes of that file, read as the link resolves when the transcript is
located and through no link put in its place later, at
`<harness>/<file name>` as located, with the directory beside the located
path.
[§DF-linked-transcript-is-held](docs/decisions/functional/linked-transcript-is-held.md#df-linked-transcript-is-held-a-transcript-reached-through-a-symbolic-link-is-held-with-the-bytes-it-leads-to)
A located transcript holds the session only when its bytes name the
session's native id: histor searches the bytes for the id and decodes no
line ([§FS-sources.4](requirements.md#4-decoding-is-not-histors)), as every harness writes it on its lines or its
session record. One that holds no bytes, as a crash or a full disk leaves,
or whose bytes never name the id, as another session's file at its path,
holds none of the session: the session is `unheld`, as one no locator finds
([§FS-keep.7](requirements.md#7-reconciling-a-scope) item 4), with its `accounting-transcripts` gap reason
`its transcript is empty` or `its transcript never names its session id` and
the paths found as its item's `paths`, and a single-target keep of it
refuses `bytes_missing`, exit 1, naming the path and the reason. Its bytes
are never held as the session's.
[§DF-transcript-names-its-session](docs/decisions/functional/transcript-names-its-session.md#df-transcript-names-its-session-a-transcript-holds-its-session-only-when-its-bytes-name-the-session)
A session that several invocation records name, in one root or in several
roots of an origin, is one session, held once and counted once by
`keep --all --dry-run`. Its naming record is the first of them that carries an
absolute `cli_session.store_path`, else the first, with roots in `keep --all` order and
records in byte order; the session is `part-of` that record's root and run, and
the dry run counts it under that root's plan-root pattern.
[§DF-session-named-once](docs/decisions/functional/session-named-once.md#df-session-named-once-a-session-several-records-name-is-held-from-the-one-that-locates-it)
Each other root whose records name it relates it too: a keep of that root
records the session `part-of` the root, from its own first record naming it,
so that root's answers, and a work's bound to it, reach the session and grade
it with its naming root's `accounting-transcripts` row.
[§DF-session-part-of-every-naming-root](docs/decisions/functional/session-part-of-every-naming-root.md#df-session-part-of-every-naming-root-every-root-that-names-a-session-relates-it)
An invocation record of a session-bearing harness, `claude-code`, `codex` or
`pi`, that names no `cli_session.id` ran a session histor cannot name, as an
attempt killed, timed out or stopped by a provider limit before its harness
reported one did. Its harness is the record's `agent_family`, or its `agent`
when it names no family, as a named session's is. With sessions
enrolled, a keep of its root records the invocation as a node,
`rhei:<origin>/<root-id>/invocation/<record>` ([§FS-identifiers.1](requirements.md#1-grammar)),
`part-of` the root and the run the record names, the record its evidence and
its `invocation_id`, `task_id`, `state` and harness its attributes, with an
`accounting-transcripts` row in state `gap`, reason `no session id`, whose
subject is the invocation. The record's bytes are held like any other and the
call reports no finding for it, so the receipt stands: nothing histor can
fetch later would name that session. An invocation of any other harness, or
of none, adds nothing. [§DF-unnamed-session-is-a-gap](docs/decisions/functional/unnamed-session-is-a-gap.md#df-unnamed-session-is-a-gap-an-agent-invocation-that-names-no-session-is-a-gap)

### 4. Decoding is not histor's

Decoding harness logs is praktor's job, through `praktor events`. Histor never
parses turns, and a synthetic adapter test does not demonstrate an installed
capability. The one field it reads from a held transcript is the model that
served each reply ([§FS-sources.8](requirements.md#8-served-models)), which is no turn: no text, tool call or
order is read.

### 5. Prompts

1. Rhei records the SHA-256 of each exact composed prompt and config, and the
   agent CLI version; strict inputs seal the machine, templates, scripts,
   settings and price book. Seals keep digests only, so histor separately
   holds the permitted underlying bytes. This is provenance under a trusted
   orchestrator, not attestation.
2. Rhei-composed prompts do not include harness-added instructions. Histor
   records the observations of the configured `instruction_files`, never a
   whole home directory.
3. A root's `rhei-prompts` row is `present` when every prompt and config its
   evidence start records name as stored originals is held with those bytes,
   and a `gap` naming the missing count otherwise. Its start records are its
   own under `runtime/evidence/runs/` and, for a Panta member, its project's
   under `.panta/runtime/evidence/runs/`, each naming an object at its own
   prefix ([§FS-workspace.1](requirements.md#1-what-a-rhei-root-keeps)). It is also a `gap` when any agent invocation
   has no start record: an invocation record whose `invocation_id` no held
   agent start record (`kind` `agent`) names, at either place, as one of a
   run made before rhei recorded evidence, with reason `N of M agent
   invocations without a start record`, where M counts the invocation
   records naming an `invocation_id`; with missing bytes too, both reasons
   are given, that one first, joined by `; `. A record naming no
   `invocation_id` is not counted here: the `accounting` row judges it.
   [§DF-every-invocation-has-its-start-record](docs/decisions/functional/every-invocation-has-its-start-record.md#df-every-invocation-has-its-start-record-rhei-prompts-is-graded-per-agent-invocation)
   A root whose start records
   name none, as a root made before rhei recorded evidence, is a `gap` with
   reason `missing_evidence`; so is its `accounting` row when it holds no
   invocation record. Absence is no positive reason
   ([§FS-coverage.1](requirements.md#1-coverage-states)), so neither is `not_applicable`.
   [§DF-absent-evidence-is-a-gap](docs/decisions/functional/absent-evidence-is-a-gap.md#df-absent-evidence-is-a-gap-a-root-that-recorded-nothing-is-a-gap-not-not_applicable)
   A root's `accounting` row is also a `gap` when any of its invocation
   records is not a JSON object, with reason `N of M invocation records
   unreadable`. [§DF-unreadable-invocation-is-reported](docs/decisions/functional/unreadable-invocation-is-reported.md#df-unreadable-invocation-is-reported-an-invocation-record-histor-cannot-read-is-reported-never-skipped)
   So is it when an agent spawn record (`runtime/spawns/*.json`, or a
   member's `.panta/runtime/spawns/*.json`, with `kind` `agent`) is not
   answered by an invocation record, with reason `N of M agent spawns
   without invocation records: S1, S2`, the unanswered records' tree paths
   sorted, M counting the agent spawn records; with both, the reasons are
   joined by `; `, unreadable first. So is it, with reason `P is not a
   directory histor can list` after those, when the root's own
   `runtime/spawns` is a symbolic link, or a member's project's
   `runtime/spawns` is there but is not a real directory histor can list,
   which the capture omits as `unlisted`, P being `runtime/spawns` or
   `.panta/runtime/spawns`: its spawns cannot be reconciled. A project with
   no `runtime/spawns` is no such gap, since a member run on its own keeps
   its records in its root. So is it, after those, with reason `N of M
   invocation records name no invocation id: P1, P2` when an invocation
   record names no `invocation_id` while a held start record, at either
   place, names one, and with reason `N of M invocation records name the
   start record of another invocation: P1, P2` after it when an invocation
   record's `invocation_id` is named by held start records none of which is
   its own: an agent's (`kind` `agent`) whose `task_id` and `state` are the
   record's. rhei writes `invocation_id`, `task_id` and `state` on every
   invocation record and on its start record, from one identity, so such a
   record was rewritten; a root none of whose start records names an
   `invocation_id` holds nothing to judge one by.
   [§DF-record-names-its-own-start-record](docs/decisions/functional/record-names-its-own-start-record.md#df-record-names-its-own-start-record-an-invocation-record-is-judged-by-its-own-start-record-and-one-that-names-none-or-anothers-is-a-gap)
   So is it, with reason `N of M invocation records
   name a model their start record did not hand: P1, P2` last, when an
   invocation record's `model` is not the model its own start record
   handed: the held configuration that start
   record stores (`config`, stored `original` or `redacted`) names it as
   `model_name`, else `model`, and with none naming one, its `argv` names it
   after `--model`. rhei writes both records once, from one resolution, so a
   record that disagrees was rewritten; a record with no held start record,
   or whose own start record hands no model, is not judged. Each
   record of these three reasons counts in its model row under no model
   (`model` `null`), so no model it names is claimed.
   [§DF-model-matches-its-start-record](docs/decisions/functional/model-matches-its-start-record.md#df-model-matches-its-start-record-an-invocation-record-whose-model-its-start-record-did-not-hand-is-a-gap)
   A spawn record is answered per
   attempt, as rhei answers it: by an invocation record of its `task` whose
   `invocation_id` ends in `::move-<moves>::attempt-<attempt>` naming the
   spawn's own `moves` and `attempt`, and whose `state`, when both name
   one, is the spawn's. Where either names no such attempt, as a record or
   spawn rhei wrote before it numbered attempts, any invocation record of the
   spawn's `task` answers it. A spawn record whose `ending` is `killed`, or
   whose `killed` count is above zero, is never answered: an attempt of its
   visit was killed together with its run, and such an attempt writes no
   invocation record, so the session it ran is named nowhere. It is no
   reason on the root's row: the keep records it as a node,
   `rhei:<origin>/<root-id>/spawn/<record>` ([§FS-identifiers.1](requirements.md#1-grammar)), `part-of` the
   root, the spawn record its evidence and its `task`, `state`, `moves`,
   `attempt`, `killed` count (at least 1) and `ending` its attributes, with
   an `accounting` row in state `gap`, reason `killed together with its run`,
   whose subject is the spawn. A capture gives a spawn subject a row only
   for a visit with a kill, never `present`, so no later capture of the root
   closes the gap: it stays in every answer that reaches the record, after
   `rhei reset` sweeps the spawn record, a later visit reuses its name, or
   the project's `runtime/spawns` is gone. Every attempt of a visit rewrites
   one spawn record, so the subject names the visit, whichever attempt the
   record names last.
   [§DF-uncovered-agent-task-is-a-gap](docs/decisions/functional/uncovered-agent-task-is-a-gap.md#df-uncovered-agent-task-is-a-gap-an-agent-task-no-invocation-record-covers-is-a-named-accounting-gap)

### 6. Forge

A forge observation comes from `keep pr:… --from-json FILE`, or from `gh` when
online. Histor never writes the forge.

1. Online, histor asks the forge's GraphQL API through `gh api graphql
   --hostname HOST` for the pull request's `number`, `url`, `state`, `title`, `body`,
   `baseRefName`, `baseRefOid`, `headRefName`, `headRefOid`,
   `headRepository{name}`, `headRepositoryOwner{login}`, `mergeCommit{oid}`,
   `mergedAt` and `isCrossRepository`, and holds the pull request object gh
   prints. It never depends on the installed gh's own `pr view --json` field
   list. A `gh` failure, or no pull request, is `source_unavailable`, exit 1.
   [§DF-forge-query](docs/decisions/functional/forge-query.md#df-forge-query-an-online-pull-request-is-asked-of-the-forges-graphql-api)
2. `--from-json` takes the same object, by the same field names, as
   `gh pr view --json` prints it; a field it lacks is recorded as null. The
   landing ([§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles) item 1) reads `state`, `mergeCommit`,
   `headRefOid` and `baseRefOid`, and `keep --help` names them.
3. The object must describe the target. Its `number`, where present, is the
   target's number, and its `url`, where present, is
   `https://HOST/OWNER/REPO/pull/N` with N the target's number and
   `HOST/OWNER/REPO` an alias of the target's repository, compared without
   regard to case. Otherwise keep refuses with `identity_conflict`, exit 2,
   naming the pull request the object describes, and appends nothing. Online,
   the object gh prints is held to the same check.
   [§DF-pr-json-names-its-target](docs/decisions/functional/pr-json-names-its-target.md#df-pr-json-names-its-target-a-pull-request-object-is-held-only-under-the-pull-request-it-describes)

### 7. Mail

A drafting session alone never establishes a sent message, and histor adds no
outgoing header. Until akoe is enrolled after confinement, a `mail:` query
answers `no_record` with coverage `not_enrolled`.

### 8. Served models

An invocation record names the model rhei requested; the model that answered
can differ, under the harness's fallback model or in a subagent. A Claude
Code transcript names it on each reply: a line whose `type` is `assistant`
carries it as `message.model`.

1. A keep holding a `claude-code` session reads `message.model` from those
   lines of its transcript and of each `*.jsonl` file it holds under the
   session's `subagents/` directory, and nothing else of any line. It reads
   them from the bytes it stages, as it stages them ([§FS-append.1](requirements.md#1-order) step 4),
   so a reply appended while the keep runs is named exactly when it is held.
   `<synthetic>`, which the harness writes for a reply no model made, an empty
   value, and a line that is not such a JSON object name no model; an escaped
   lone UTF-16 surrogate in a line, which the harness can write, is read as
   U+FFFD, so the line still names its model. Each line is read as its bytes
   pass, never held whole, so a keep's memory does not grow with a line's
   length any more than with a file's ([§FS-append.1](requirements.md#1-order) step 4): the reading
   keeps only the line's `type`, its `message.model`, each the last of a
   repeated key, and how deep it is. A line whose arrays and objects nest
   deeper than 127, as a strict JSON reader refuses, or whose `message.model`
   is longer than 1024 bytes, names no model.
   [§DF-served-model-read-as-it-passes](docs/decisions/functional/served-model-read-as-it-passes.md#df-served-model-read-as-it-passes-a-transcript-line-is-read-for-its-model-as-its-bytes-pass)
   The session's item row records
   them as `served`: one `{transcript, models}` row per file that names a
   model, `transcript` its path under the session (`claude-code/<file name>`
   for the transcript) and `models` the distinct models it names, sorted. A
   session of another harness records none. The `served` rows are part of the
   session's inventory ([§FS-append.3](requirements.md#3-idempotency)), so a keep whose rows differ from those
   of the capture it would repeat, such as one of a session held before
   histor read served models, is a new observation and records them.
   [§DF-served-models](docs/decisions/functional/served-models.md#df-served-models-a-model-row-names-the-model-that-served-it)
2. Trace joins them to each invocation model row ([§FS-sources.1](requirements.md#1-what-each-source-can-establish)) through its
   `transcripts`, from the newest reached capture of each session. The row
   names the model its invocations requested when that model served one of
   its sessions' own transcripts, a subagent's aside, or when those name
   none; otherwise it names the first model they served, in byte order, and
   keeps the requested one as `requested`.
3. Each other model a transcript of the row's sessions served, its
   transcript or a subagent's, that no invocation row of the same `subject`,
   `role` and `harness` names, adds such a row for the row's requested model,
   so the transcripts of rows that requested different models are never
   counted under one of them: `source_unit` `transcript`,
   `invocations` the number of those transcripts it served, `requested` the
   row's requested model unless it is this one (item 4),
   `known_micro_usd` `null` and `unknown_count` `0`, since its invocations'
   row counts their whole spend ([§FS-coverage.6](requirements.md#6-models-and-cost) item 4), `prompts` empty,
   `transcripts` the sessions it served in, and as evidence the session's
   capture with the first such transcript's path as locator.
4. A row whose model is the one requested carries no `requested`, so a
   session served by the model rhei requested, and one held before histor
   read served models until a keep captures it again (item 1), leave the rows
   as they were.
5. An unrecorded session ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)) whose newest reached capture holds
   it, and that no invocation model row of the answer names in its
   `transcripts`, adds a row per model a transcript of it served, its own or
   a subagent's: `subject` the session, `role` `unrecorded`, `harness` its
   harness, `source_unit` `transcript`, `invocations` the number of its
   transcripts that model served, `known_micro_usd` `null` and
   `unknown_count` the same number, since no record holds its spend,
   `prompts` empty, `transcripts` the session, and as evidence its capture
   with the first such transcript's path as locator. A session whose
   transcripts name no model adds one such row with `model` `null`,
   counting 1, its locator `null`. [§DF-unrecorded-session-is-kept-for-its-work](docs/decisions/functional/unrecorded-session-is-kept-for-its-work.md#df-unrecorded-session-is-kept-for-its-work-a-session-no-accounting-names-is-kept-when-a-keep-names-its-work-and-answers-for-it-as-unrecorded)
6. A subagent whose transcript the session does not hold names no model, so
   the rows cannot be complete without it: its session's
   `accounting-transcripts` row is a `gap` that names it ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)), and
   every answer reaching the session says so.
   [§DF-subagent-is-part-of-its-session](docs/decisions/functional/subagent-is-part-of-its-session.md#df-subagent-is-part-of-its-session-a-subagents-transcript-is-held-as-part-of-its-session)

## FS-coverage: graded answers and named gaps

### 1. Coverage states

`present`, `not_enrolled`, `not_applicable` (which needs a positive,
conditional reason), `gap`, `unsupported` and `erased`. A missing *required*
byte or capability makes an answer `partial`. A missing *optional* capability
is reported and fails nothing.

### 2. Basis and evidence

A relation's basis is `recorded` (the producer wrote it), `observed` (histor
or the forge saw it) or `declared` (a person or caller asserted it). Evidence
is `{record, object, locator}`.

### 3. Candidates

Inferred matches — patch-id, time or directory overlap, ambiguous commit
events — are candidates. They are listed separately and never satisfy an
obligation. The patch-ids that tell a rebase merge from a squash
among an observed merge commit's own commits pair nothing and are not
candidates. [§FS-revisions.7](requirements.md#7-branches-stacks-merge-styles)

### 4. Native commit associations

A native commit association needs a successful operation plus one of:

1. the full resulting oid and repository;
2. a unique recorded before/after transition;
3. a truncated oid with a retained uniqueness proof.

A matching subject, a matching time, or exit zero alone never suffices.

### 5. Line editors

An observed line editor needs before/after blob or range evidence, the model
segment at the edit, and the retained transformations through later edits. An
unknown intervening edit makes the editor `unavailable`, with the gap
`editor_unavailable`; it never means a human did it.

### 6. Models and cost

1. Requested and reported model ids stay distinct: a row names the model
   that served, and keeps the requested one as `requested` where they differ
   ([§FS-sources.8](requirements.md#8-served-models)).
2. An unknown cost or count is `null`, never 0.
3. Invocation, session, transcript and turn units stay separate.
4. Several models on one work are listed as rows, such as
   `implement / model-a / harness-a / 3` and `review / model-b / harness-b / 2`,
   with no averaging and no double-counting of cumulative spend.

## FS-witness: an outside checkpoint of the chain

### 1. Payload

A checkpoint is the canonical JSON
`{schema: "histor.witness.v1", scope, seq, head, previous}`: the scope id, the
published record's `seq` and id, and the previously published head or `null`.
It carries no content, labels, paths or times, though its cadence leaks.

### 2. Modes and independence

1. Modes are `off`, `append-only` and `git-backup`.
2. Independent trust needs a pinned, authenticated `verifier` and controls the
   writer cannot rewrite or delete. A signature, or a branch protected by the
   same admin, is not enough. No waiver lets a non-independent witness count.
3. An endpoint rejects a decreasing sequence and a conflicting head: its last
   checkpoint must name the publishing chain's own record at that `seq`, one
   the chain would verify `equal` or `behind`
   ([§FS-witness.4](requirements.md#4-verifying)). A forked chain therefore
   never publishes past another chain's checkpoint: nothing is written and the
   publication fails with `witness_failed`. The endpoint is read as verify
   reads it: one with no line, missing or empty, admits the first checkpoint,
   and one whose last line is not one canonical checkpoint of this scope, such
   as a torn append, admits none until it is repaired.
   [§DF-witness-endpoint-last-line](docs/decisions/functional/witness-endpoint-last-line.md#df-witness-endpoint-last-line-publication-reads-an-endpoint-as-verify-reads-it)

### 3. Publishing

1. Only `keep --all --publish-witness` and `keep --publish-witness` publish,
   and they record the checkpoint in `witness/last-published.json` under the
   lock. The site signer of [§FS-replica.12](requirements.md#12-outside-evidence) is an external, authenticated
   publisher of replica checkpoints with durable manifests; it is not this
   publication path.
2. With the witness off, `keep --publish-witness` reports the state
   `not_configured`, exit 0. It prints
   `{schema: "histor.publish.v1", witness: {state, seq, head}}`, with the
   state `published` or `not_configured`.
3. Under `append-only` the checkpoint is appended as one canonical line to
   `path`, on a line of its own even after a last checkpoint that lacks its
   line feed; under `git-backup` it is committed as `histor-witness.json` in the
   repository at `path`, which histor never pushes. The `git-backup`
   endpoint's last checkpoint is the one committed at that repository's
   `HEAD`, never the working tree's file, so a checkpoint whose commit failed
   is committed by the next publication. A checkpoint equal to the
   last one published is not written again. Publishing again at the head last
   published repeats that checkpoint, its `previous` included, so
   `witness/last-published.json` still holds what the endpoint holds for
   that `seq`.
4. A failed publication never un-holds durable custody: the result is still
   printed, and the exit is 1 with `witness_failed`.

### 4. Verifying

Verify reads a checkpoint only from `--witness-file`; fetching it is the
caller's step.

| State | Meaning | Finding |
|---|---|---|
| `not_configured` | Witness off and no file given. | none |
| `unavailable` | The file is missing, unreadable or empty, no readable `HEAD` record exists to place its checkpoint on, or a pinned verifier that never ran leaves an `equal` or `behind` checkpoint unauthenticated. | none |
| `malformed` | Its last line is not one canonical `histor.witness.v1` checkpoint ([§FS-witness.1](requirements.md#1-payload)). | none |
| `foreign` | The checkpoint names another scope id. | `witness_foreign` |
| `equal` | The checkpoint names the local record at its `seq`, which is `HEAD`. | none |
| `behind` | The checkpoint names a proper ancestor of `HEAD`. | none |
| `ahead` | The checkpoint's `seq` is beyond `HEAD`. | `witness_ahead` |
| `conflict` | The local record at the checkpoint's `seq` differs. | `witness_conflict` |
| `invalid_signature` | The checkpoint fails its verifier. | `witness_invalid_signature` |

A given file is always read, whatever the mode and whatever the chain's
state, and every state a well-formed checkpoint reaches carries its `seq` and
`head`: a checkpoint is `foreign` whenever a scope is known, even when no
`HEAD` record reads. [§DF-unplaced-witness](docs/decisions/functional/unplaced-witness.md#df-unplaced-witness-a-given-checkpoint-is-always-read-even-without-a-chain)

`ahead`, `conflict`, `foreign` and `invalid_signature` always fail: a
checkpoint that does not describe this chain cannot be told from a replaced
one. A `malformed` file, like a missing one, is no evidence, so it fails only
`--require-witness`. A reformatted checkpoint is not repaired: its verifier
authenticates bytes.
[§DF-local-verify](docs/decisions/functional/local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports)

**The verifier.** `[witness] verifier` is `<program>@sha256:<64hex>`: the
program's own SHA-256 pins it. `<program>` is an absolute path, and verify
hashes and runs that one file, never searching the working directory or
`PATH`. Verify runs it with the checkpoint file as its one argument, no shell
and no input; exit 0 authenticates the checkpoint, and any other end of a
program that ran is `invalid_signature`, whose finding says the verifier
rejected the checkpoint. A program that is not an absolute path, whose bytes
differ from the pin, or that cannot be started, such as a file without the
execute bit, never ran, which costs only authentication: it leaves an `equal`
or `behind` state `unavailable`, and a `conflict` stays `conflict`, as
`ahead` and `foreign` already do. The verify witness carries `authenticated`, `true` only
when the verifier accepted the checkpoint, so an `equal` without it shows why
`--require-witness` fails: only an authenticated `equal` satisfies it.
[§DF-local-verify](docs/decisions/functional/local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports) [§DF-verifier-path](docs/decisions/functional/verifier-path.md#df-verifier-path-the-witness-verifier-is-pinned-by-absolute-path) [§DF-verifier-not-run](docs/decisions/functional/verifier-not-run.md#df-verifier-not-run-a-verifier-that-cannot-be-started-leaves-the-witness-unavailable)

## FS-replica: custody copies at an enrolled home

`histor replica` keeps a custody copy of an origin's scopes at an enrolled
home, under the conditions of [§FS-privacy.3](requirements.md#3-what-histor-never-takes). An origin is the machine whose
vault a scope's records are written in; a home keeps the copy. A home is a
guest, a container or a virtual machine, on a host the owner administers: the
receiver runs in the guest, while the host holds the copy's datasets in its
storage pool, called the pool here, keeps their snapshots, and runs the
checks, the signer and the guard of [§FS-replica.12](requirements.md#12-outside-evidence) out of the guest's reach.
Both sides run the one `histor` binary, and the copy is a v1 vault per scope
and epoch ([§FS-vault.1](requirements.md#1-layout)) that only the receiving uid writes, by admission, repair
and `erase-confirm`. The copy adds custody, not answers:
home reads are the ordinary verbs on a replica epoch, and the sender changes
nothing in an origin vault. Every example here is synthetic.
[§DF-replica-verb](docs/decisions/functional/replica-verb.md#df-replica-verb-replica-is-a-thirteenth-verb-in-the-one-binary) [§DA-replica-transport](docs/decisions/architectural/replica-transport.md#da-replica-transport-an-ssh-forced-command-per-connection-plaintext-objects-and-checks-outside-the-guest)

### 1. Roles and forms

| Form | Side | What it does |
|---|---|---|
| `replica send --config FILE (--via PROGRAM [ARG]... \| --stdio) [--hold DURATION]` | origin | Sends each configured scope's eligible records home ([§FS-replica.9](requirements.md#9-the-sender)). |
| `replica receive [--enrollment FILE]` | home | Admits one connection's units ([§FS-replica.6](requirements.md#6-admission)). |
| `replica status --config FILE [--scope NAME]` | origin | Prints the sender's local state ([§FS-replica.9](requirements.md#9-the-sender) item 9). |
| `replica erase-confirm [--enrollment FILE] SCOPE_ID EPOCH INTENT` | home | Deletes one erasure's targets from a replica epoch ([§FS-replica.10](requirements.md#10-erasure-at-home)). |

1. `--via` takes the rest of the command line: PROGRAM is an absolute path,
   run with its arguments, no shell and no `PATH` search, and the protocol
   runs over its stdin and stdout. `--stdio` runs the protocol over histor's
   own stdin and stdout, for a forced command. Neither form, both, or a
   relative PROGRAM is `usage`, exit 2, and so is `--via` under `--offline`,
   before the configuration is read ([§FS-cli.2](requirements.md#2-global-options) item 3). Histor adds nothing to the child's
   environment, sends its stderr to `/dev/null`, and after `bye` waits 10 s,
   then kills it. Histor holds no socket, key or SSH knowledge: the transport
   authenticates, and one connection is one invocation.
2. `receive` takes a fixed argument vector and ignores
   `SSH_ORIGINAL_COMMAND`: an extra argument is `usage`, exit 2, before stdin
   is read. The global `--scope`, `--store`, `--format` and `--json` are
   `usage`, exit 2; `--offline` is accepted, since receive opens no channel
   of its own. Before it reads the enrollment or any frame, receive reads the
   `Umask:` line of `/proc/self/status` and refuses with `usage`, exit 2, a
   umask that masks any bit of 0750 (`umask & 0o750` not zero), its owner's
   or its group's: admitted files would not be group-readable, or the
   receiving uid could not write, search or read what it made, and without
   `chmod` nothing would set their modes right ([§FS-replica.3](requirements.md#3-layout-and-staging) item 5).
   Such umasks as 022, 027 and 007 pass.
3. `receive` and `erase-confirm` refuse a vault that is not an enrolled
   replica epoch. That guards against an accident, such as the owner naming an
   origin vault; it authenticates nothing.
4. There is no `set-aside`: recovery from a bad home history is a new epoch
   ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records)). Nor is there an `erase-decline`, which would have no
   effect in histor, an `epoch-open`, since receive creates an epoch's vault
   on its first admission, or an `accept-epoch`, since the sender accepts an
   epoch in band.
5. DURATION, in `--hold` and in the configuration's `hold`, is a whole number
   of hours with the suffix `h`, such as `24h` or `48h`, written without a
   leading zero and at most 2³² hours, so that each hold has one spelling
   and none overflows a count of seconds: `0h`, `024h` and `4294967297h`
   are not DURATIONs. `--hold` also takes `0`, the one spelling of no hold.
   Anything else is `usage`, exit 2.

### 2. Enrollment

1. The enrollment is a `histor.home.v1` TOML file of at most 1 MiB,
   `/etc/histor/home.toml` unless `--enrollment` names another, whose
   `schema` is `"histor.home.v1"`. The site writes it; receive and
   erase-confirm only read it. Without a readable, valid enrollment, either
   exits 2, and receive sends no frame.
2. The file is opened `O_NOFOLLOW|O_NONBLOCK` and must be a regular file by
   `fstat` before any byte of it is read. A release build refuses an
   enrollment file that the running uid owns or may be able to write. One
   another uid owns is refused when anyone but its owner may write it, by
   its group or others write bit, whatever groups the process is in: a POSIX
   ACL that lets a named user write sets the mask the group bits show. It is
   refused too when the process is root or holds any effective capability,
   by the `Uid:` and `CapEff:` lines of `/proc/self/status`, since either
   can write a file whatever its mode. Only a `failpoints` test build accepts
   a file of mode 0444 that the running uid owns, for the isolated proof
   ([§FS-acceptance.7](requirements.md#7-the-replicas-proof)).
3. Each `[[receiver]]` entry is one (machine, organization). It names `user`,
   `uid`, `organization`, `tree`, `incoming`, `control`, `session_lock` and
   `retired`, and the finite limits `max_object_bytes`, `max_record_bytes`,
   `session_bytes`, `day_bytes` and `day_records`. `uid` and the limits are
   integers, byte counts and a record count, the uid below 2³² and each
   limit at least 1; `retired` is a boolean; `tree`, `incoming`, `control`
   and `session_lock` are absolute paths; `user` is 1 to 32 characters of
   `[a-z0-9_-]`; and `organization` is 1 to 64 characters of `[a-z0-9-]`.
   `allow_same_device`, a boolean, is the one optional key ([§FS-replica.3](requirements.md#3-layout-and-staging)
   item 3). A missing key, or an unknown one, makes the enrollment invalid,
   and so do two entries that name one `uid`.
4. Each entry's `[[receiver.scope]]` rows name `id`, the full 32-hex scope id
   the owner pins, with no trust on first use; `policies`, the list of 64-hex
   policy object ids admission accepts ([§FS-replica.6](requirements.md#6-admission) item 2); `epoch`, the
   live epoch, an integer of at least 1; `frozen`, the list of the frozen
   epochs' integers, each below `epoch` and none twice; and
   `control_verifier`, a `<program>@sha256:<64hex>` pinned as a witness
   verifier is ([§FS-witness.4](requirements.md#4-verifying)). Two rows of one entry that name one `id` make
   the enrollment invalid. Every verifier of a signed
   statement, this one and the sender's `ack_verifier` and `control_verifier`,
   runs as a witness verifier does, with the statement's path as its one
   argument, no shell and no input, and the signature beside it at that path
   plus `.sig`. Histor passes no namespace: the pinned program fixes its own,
   `histor-control` for a control verifier and `histor-ack` for an
   acknowledgement verifier. A verifier home runs gets no environment but
   `PATH=/usr/bin:/bin`: a session's environment is partly the peer's, such
   as `SSH_ORIGINAL_COMMAND` and any variable the transport passes, and none
   of it reaches the program that authenticates a statement. The sender's
   verifiers, like a witness verifier, run in the owner's environment. Exit 0
   authenticates the statement, and any other end of a program that ran
   rejects it: its signature failed. A
   program that is not an absolute path, whose bytes differ from its pin, or
   that cannot be started never ran, as for a witness verifier: the
   statement is not authenticated, and its signature has not failed. The
   pin is checked by reading the program's path, and that path is then
   run, so it holds the program to its bytes as installed, not against a
   writer that replaces it between the read and the run: the site installs
   every verifier, and each directory above it, writable by root alone, so
   neither a receiving uid nor an agent can replace one.
   [§DF-verifier-not-run](docs/decisions/functional/verifier-not-run.md#df-verifier-not-run-a-verifier-that-cannot-be-started-leaves-the-witness-unavailable)
5. The connection belongs to the entry whose `uid` is the process's, read
   from the `Uid:` line of `/proc/self/status`, whose real and effective uids
   must be equal. A uid no entry names, or a `retired` one, is a session
   `refused{scope_forbidden}`, exit 1, sent before any frame is read; so is
   a process whose real and effective uids differ. A retired entry's refusal
   is written to the sessions ledger of the tree it names ([§FS-replica.7](requirements.md#7-ledger)
   item 2), so the owner sees a retired sender that still connects.
6. The owner enrolls limits only at or below an admission bound measured by
   the replica's proof in the home's own resource limits, unisolated there
   ([§FS-acceptance.7](requirements.md#7-the-replicas-proof) item 7). A scope does not
   cross its admitted bound: a record past `max_record_bytes` is refused, and
   the origin keeps custody, until the owner enrolls a new measured bound or
   capture changes and is tested. A unit's records are held in memory until
   its commit while its objects stream to disk, so the bound is measured at
   a `session_bytes` too, with a unit whose records reach it, and the owner
   enrolls `session_bytes`, like the record and object limits, only at or
   below the one measured.
7. A synthetic enrollment of one machine's organization `demo`:

   ```toml
   schema = "histor.home.v1"

   [[receiver]]
   user = "replica-m1-demo"
   uid = 2001
   organization = "demo"
   tree = "/srv/replica/demo/m1"
   incoming = "/srv/replica-incoming/demo/m1"
   control = "/srv/replica-control/demo/m1"
   session_lock = "/run/lock/replica-demo-m1.lock"
   retired = false
   max_object_bytes = 268435456
   max_record_bytes = 1048576
   session_bytes = 536870912
   day_bytes = 8589934592
   day_records = 100000

   [[receiver.scope]]
   id = "0123456789abcdef0123456789abcdef"
   policies = ["1111111111111111111111111111111111111111111111111111111111111111"]
   epoch = 1
   frozen = []
   control_verifier = "/usr/local/libexec/demo-control-verify@sha256:2222222222222222222222222222222222222222222222222222222222222222"
   ```

### 3. Layout and staging

1. The enrollment's `tree` is one (machine, organization) receiving root.
   Each epoch of a scope is a sibling vault in it, `<tree>/<scope_id>.e<N>/`,
   named by the full 32-hex scope id and the epoch's decimal number, so two
   scope ids that share a prefix never share a directory.
2. Beside the vaults, never inside one: each epoch's monthly ledger files and
   its `<scope_id>.e<N>.acked`, and the tree's monthly sessions ledger
   ([§FS-replica.7](requirements.md#7-ledger)).
3. Buffers live in `<incoming>/<scope_id>.e<N>/<session>/`, a fresh
   directory per session, named by 32 random lowercase hex digits, on which
   the session holds an exclusive `flock` for its life. Each buffer is created `O_CREAT|O_EXCL|O_NOFOLLOW`
   with mode 0600 and filled through one fixed buffer, hashed as it is
   written. Receive refuses to start when its entry's `incoming` and `tree`
   are on one device (`st_dev`), or either is not a directory it can list
   and search, as it refuses an
   invalid enrollment: `usage`, exit 2, and no frame ([§FS-replica.2](requirements.md#2-enrollment) item 1).
   Only a `failpoints` test build accepts
   `allow_same_device = true`, which lifts that check for the isolated proof
   ([§FS-acceptance.7](requirements.md#7-the-replicas-proof)); a release build refuses an enrollment that sets it, as
   invalid. Nothing is written to the system's temporary directory. A session
   directory whose lock is free belonged to a dead session, and the next
   receive removes it once it holds `session_lock`, before it reads any
   frame; it passes over any entry of `incoming` not named in this form, and
   any that is not a directory.
4. Admission re-stages each buffered file through the append path into the
   vault's own `tmp/`, under the vault lock, hashing and compressing it again
   ([§FS-append.1](requirements.md#1-order) step 4): a rename between the two mounts would fail, and the
   re-stage publishes exactly the bytes it hashed.
5. Every directory the replica path creates, in a vault and beside it, is
   created with mode 0750 and every file with 0640, explicitly and whatever
   the process umask. The site creates `tree` setgid and owned by the
   reading group, so directories read 02750 and inherit that group. Here,
   on the receiving side, histor never calls `chmod` or sets the umask, so
   it refuses a umask that masks any bit of those modes ([§FS-replica.1](requirements.md#1-roles-and-forms)
   item 2). The sender's state directory, which no reader shares, sets its
   own modes ([§FS-replica.9](requirements.md#9-the-sender) item 6). Only the receiving uid can write a replica
   epoch: its files are that uid's, readers get group read alone, and the site
   gives that uid no command but `receive`, beside the `erase-confirm` the
   host runs as it.
6. `control` is the receiver's control mount, a directory the host writes,
   each file root-owned 0644, and the receiver only reads. It holds
   `acks/<scope_id>.e<N>.<intent hex>.json` ([§FS-replica.10](requirements.md#10-erasure-at-home) item 4),
   `epochs/<scope_id>.e<N>.json` ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 1) and
   `resume/<organization>.json` ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6), each with its
   signature at the same name plus `.sig`; `repair/<scope_id>.e<N>`
   ([§FS-replica.8](requirements.md#8-repair) item 1); and `suspend/` ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 5).
   `<organization>` is the entry's `organization`. The receiver opens each
   file `O_NOFOLLOW|O_NONBLOCK` and requires, by `fstat`, a regular file with
   one link, not owned by the receiving uid and writable by its owner alone;
   as for the enrollment ([§FS-replica.2](requirements.md#2-enrollment) item 2), only a `failpoints` test build
   also accepts a file of mode 0444 that the receiving uid owns, for the
   isolated proof. It then reads the file capped: 1 MiB for a repair list,
   512 KiB for a control record, 64 KiB for an acknowledgement or a resume
   record, and 8 KiB for a signature. It reads at most 1024 acknowledgements
   and 256 suspension entries. A control record that fails this is
   `epoch_control_invalid`; an acknowledgement, a resume record or a repair
   list that fails it is passed over, and the session goes on.
7. A snapshot taken during a session can retain that session's refused bytes
   if its buffers are snapshotted. Unsnapshotted `.incoming` closes that
   transport-buffer gap; a snapshot of `V/tmp/` or uncommitted publications
   during admission can still retain later-refused bytes. Live cleanup does
   not delete snapshots. Example: A snapshot taken while X is in `V/tmp/`
   retains it after the unit is refused. Here V is the epoch's vault, and
   `.incoming` the enrollment's `incoming`.

### 4. Protocol

1. `histor.replica.v1` is a stream of frames: a big-endian u32 payload length,
   a u8 type and the payload. Each type's cap is checked before any payload
   byte is read. Control payloads are canonical JSON
   ([§FS-canonical-json](requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes)) of at most 1 MiB; unknown fields are refused, and no
   payload has a free-text field. Ids are typed and full: a scope id is 32
   lowercase hex, a record id `record:` and 64, an object or policy id
   `object:` and 64, as records carry them ([§FS-identifiers.1](requirements.md#1-grammar)), and a fault
   id 64 lowercase hex. A head is
   `{seq, head}`, a record's `seq` and id. `seq`, sizes and counts are
   canonical decimal strings, and so are epoch ids, starting at `"1"`. A
   decoded payload is never echoed: a field that names nothing home knows,
   such as an unknown kind or code, is judged by its form alone.

   | Type | Frame | From | Payload |
   |---|---|---|---|
   | `01` | hello | sender | `{schema, protocol, histor, record_schema, max_record_bytes, scopes, acked}` (item 2) |
   | `02` | state | home | `{scope, epoch, verdict, code, head, fork_seq, max_record_bytes, max_object_bytes, session_bytes, repair, acks, resume, control}`, one per offered scope (item 3) |
   | `03` | record | sender | one record's canonical bytes, at most the session's `max_record_bytes` |
   | `04` | need | home | `{ids}`: at most 4096 sorted object ids; an empty `ids` ends the requests |
   | `05` | object | sender | `{id, size}`, followed by data frames |
   | `06` | gone | sender | `{id}`: a needed object the sender sends no byte of: one the unit's own erasure withholds, or a repair id it does not serve ([§FS-replica.8](requirements.md#8-repair) item 2) |
   | `07` | commit | sender | `{}`: ends a unit |
   | `08` | receipt | home | `{scope, epoch, head}`: the unit's new head |
   | `09` | refused | home | `{scope, code, detail}`; a null `scope` ends the session |
   | `0A` | next | sender | `{}`: ends the current scope |
   | `0B` | bye | sender | `{}`: ends the session |
   | `0C` | abort | sender | `{scope}`: discards the scope's current unit |
   | `0D` | data | sender | raw object bytes, at most 1 MiB a frame, until `size` is reached |

   A `refused` frame's `detail` is null or an object with one typed field:
   `limit`, one of `record`, `object` or `unit`; `policy`, the offered policy
   id of a `policy_unpinned`; or `record` or `object`, the id a refusal
   concerns. A relayed file travels as `{statement, sig}`, the file's bytes
   and its signature's in standard padded base64: opaque bytes the sender
   verifies, not text.
2. The hello's `schema` is `"histor.replica.v1"`, `protocol` the JSON integer
   1, `histor` the sender's version, at most 64 characters of `[0-9a-z.+-]`,
   `record_schema` `"histor.record.v1"`, and `max_record_bytes` the sender's
   limit. Each entry of `scopes` is `{scope, epoch, control, origin, offer, sticky, kinds}`:
   - `scope` is a scope id, and no two entries name one;
   - `epoch` is the sender's accepted epoch;
   - `control` is the SHA-256, 64 lowercase hex, of the control record's
     bytes the sender accepted `epoch` with and keeps ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records)
     item 3), or null on epoch 1, which it accepts with none;
   - `origin` is the origin's last captured head, untrusted, or null when
     the sender could not read it;
   - `offer` is the head through which the sender offers records: the later
     of its eligible head and its stored receipt, or null when it has neither
     ([§FS-replica.9](requirements.md#9-the-sender) item 3);
   - `sticky` is null or `{code, fault}`: `code` is the scope's own sticky
     code, or the organization's when the scope has none, and `fault` the
     organization's fault id, its last fault entry's, null when only the
     scope's code holds ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6);
   - `kinds` is the sorted record kinds of the scope's records past the
     receipt through the offer, each named once in 1 to 32 characters of
     `[a-z-]`.

   Each entry of `acked` is `{scope, epoch, intent}`, an acknowledgement the
   sender verified and stored and has on its `echo` list ([§FS-replica.10](requirements.md#10-erasure-at-home)
   item 6). The hello carries no scope name and no keep status. At most 256
   scopes and 1024 acknowledgements.
3. Home answers the hello with one state frame per offered scope, in the
   hello's order, before any unit. `epoch` is the enrolled live epoch, null
   for a scope home has not enrolled, and `head` home's head in it, null
   while its vault does not exist and for a `refused` verdict. A head is
   reported only once it is durable: home fsyncs the vault's directory
   after it reads `HEAD`, as a local retry does ([§FS-append.2](requirements.md#2-crashes) item 4), so a
   `HEAD` that a commit refused `io_failed` left unsynced ([§FS-replica.5](requirements.md#5-commit-units)
   item 5) is durable before a sender takes it for a lost receipt
   ([§FS-replica.9](requirements.md#9-the-sender) item 5), and a fsync that fails refuses the scope
   `io_failed` as the view's code. `verdict`, computed from that vault
   opened read-only, is:
   - `send` when home's head is below the offer's `seq`, or null while the
     offer is not: the sender sends from home's head, or from genesis;
   - `noop` when home's head is the offer, or the offer is null and home
     holds no record past genesis;
   - `behind` when home holds records past the offer: its record at the
     offer's `seq` is the offer, or the offer is null, and its head is
     further on;
   - `diverged` when home's record at the offer's `seq` is another record,
     with that `seq` as `fork_seq`;
   - `refused`, with its `code`, for a refusal before any unit:
     `scope_forbidden` for an unenrolled scope, which the ledger counts
     without naming it, `epoch_unaccepted`, `epoch_control_invalid`,
     `home_suspended`, `protocol_unsupported` for a kind in `kinds` that home
     does not know, or the finding code of a view home could not build, or
     `identity_conflict` for an epoch vault whose genesis is not the pinned
     id. The first of these that holds, in the order `scope_forbidden`,
     `protocol_unsupported`, `home_suspended`, `epoch_control_invalid`,
     `epoch_unaccepted`, then the view's, is the scope's code, so a scope
     whose control is invalid is refused before its epoch is compared or its
     vault read. A hello of the live epoch whose `control` does not name the
     live control's bytes is `epoch_control_invalid` too
     ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 2), once the epoch is compared and before the vault
     is read.

   `code` and `fork_seq` are null otherwise. The limits are the session's:
   `max_record_bytes` the smaller of the enrolled and the hello's
   ([§FS-replica.6](requirements.md#6-admission) item 1), and `max_object_bytes` and `session_bytes` the
   enrolled ones, against which the sender sizes each unit before its first
   object byte ([§FS-replica.5](requirements.md#5-commit-units) item 4). `repair` is `true` when home
   opens the scope with repair pages ([§FS-replica.8](requirements.md#8-repair)). `acks` holds at most 256
   relayed acknowledgements of the scope's live and frozen epochs, as many as
   keep the frame within its cap, and none when `control` is attached; the
   rest follow in later sessions, as those relayed are echoed or the host
   removes them ([§FS-replica.10](requirements.md#10-erasure-at-home) item 5). `resume` is the relayed resume record, in the
   session's first state frame only, or null; and `control` is the live
   epoch's relayed control record when `code` is `epoch_unaccepted`, else
   null.
4. After the state frames the sender takes the offered scopes in the hello's
   order and ends each with `next`, even one it sends nothing for; `bye`
   follows the last. A scope whose `repair` is `true` opens with home's repair
   pages, which the sender answers to home's empty page even for a scope it
   refuses or holds sticky ([§FS-replica.8](requirements.md#8-repair) item 2). Then a `send` scope's units
   follow, unless the sender refuses the scope or holds it sticky. A unit
   ([§FS-replica.5](requirements.md#5-commit-units)) is its record frames in `seq` order, home answering each
   record with the need pages of the objects that record names, each page's
   ids answered once, in any order, with an object frame and its data or with
   `gone`, until home's empty page; the sender then sends the unit's next
   record or `commit`, which home answers with a receipt or a refusal. Home
   thus asks for an object before it has seen a later record of the unit
   that erases it, which the sender answers `gone` ([§FS-replica.5](requirements.md#5-commit-units) item 1). An
   object's data frames are never empty and never pass its `size`. `abort`
   discards the current unit at any frame boundary of it, between two data
   frames of one object too, and `next` cuts it short there as well. A
   repair page is no unit: neither frame may come before its empty page. A `refused` frame that names a scope ends that scope: home reads
   and discards the object, `gone`, data and `abort` frames the sender had
   already sent, and the sender's next frame after them is its `next`.
   The sender reads nothing between a page's answers, so one that leaves a
   unit by `abort` before home's empty page may not have read home's refusal
   of the scope, sent at an earlier answer of that page: it sends the
   scope's `next` and nothing else of it ([§FS-replica.5](requirements.md#5-commit-units) item 2),
   and the first frame it reads after that `next`, in a later scope or, past
   the last, in the 10 s it waits after `bye` ([§FS-replica.1](requirements.md#1-roles-and-forms) item 1),
   may be that refusal. It is no frame outside the protocol: it ends the
   scope with home's code in place of `sent` or `held`, never in place of a
   code of the sender's own, and the sender reads on.
5. An unknown frame type, a frame out of sequence or a length over its cap
   ends the session with a scope-less `refused{protocol_violation}`. A record
   frame longer than the session's `max_record_bytes` is the one exception:
   it is `unit_too_large` with `limit: record`, before any payload byte is
   read, and it too ends the session ([§FS-replica.6](requirements.md#6-admission) item 1). A frame's
   sequence is judged from its type before its cap, so an out-of-sequence
   frame of any length is `protocol_violation`, and a payload that does not
   decode is `protocol_violation` too. End of input before the hello is
   complete ends the session as `protocol_violation`; after it, end of
   input, at a frame boundary or inside a frame, ends the session as `bye`
   does and cuts short the unit in progress ([§FS-replica.5](requirements.md#5-commit-units) item 5). Home
   reads nothing after `bye`.
6. Protocol version 1 is the only one accepted. Compatibility with an older
   protocol is promised only where it is implemented and tested, for N and
   N-1 where such a pair exists, and support for N-1 lands only with a
   cross-version pipe-pair test. An unknown protocol, a hello that names
   another `schema`, `protocol` or `record_schema` than version 1's, is
   `protocol_unsupported` before any state frame, judged before the hello's
   other fields, and a kind that one
   scope's `kinds` names and home does not know refuses that scope in its
   state frame while another proceeds. Home still validates every record it
   receives, not what the hello declared: an unknown record schema or kind
   is refused before any of that record's objects stream.

### 5. Commit units

1. A unit is one record, extended through the `erase-intent` and
   `erase-complete` records that the objects it names need: an object erased
   later in the chain travels as `gone`, in the unit that also carries the
   erasure withholding it. Home accepts any unit within its limits; the
   sender sends minimal ones. [§DF-replica-commit-unit](docs/decisions/functional/replica-commit-unit.md#df-replica-commit-unit-home-commits-one-record-at-a-time-with-the-erasures-it-needs)
2. The sender reads the origin's `HEAD` once, safely, and that read is the
   cut. It computes the effective erasures afresh from the cut, never from a
   cache, and re-reads `HEAD` before each object and before `commit`. A new
   erasure that targets an object of the current unit sends `abort`, restarts
   from the new cut and counts in `erased_in_flight`. A session sends no
   record past its hello's offer, so a unit that the new erasure extends past
   the offer waits for a later session, and so does a unit aborted before
   home's empty page, whose scope home may have refused at an earlier answer
   of that page ([§FS-replica.4](requirements.md#4-protocol) item 4). A missing object that
   no erasure withholds is `bytes_missing`.
3. A unit is eligible only when every record in it has passed the hold
   ([§FS-replica.9](requirements.md#9-the-sender) item 3).
4. Before the first object byte, a bounded pass decodes, hashes and sizes
   each object that the unit's records are the first on the chain to name,
   no erasure through the unit withholds and the accepted epoch's carried
   set does not hold, the bytes home lacks, and the
   limits of home's state frame ([§FS-replica.4](requirements.md#4-protocol) item 3)
   are checked: a record over its `max_record_bytes`, an object over the
   smaller of its `max_object_bytes` and the sender's own, or a unit whose
   records and those objects together exceed its `session_bytes`, which no
   session could carry, is `unit_too_large` with its `limit`, reported on
   every run and never retried as transient. The pass stops at the first
   limit passed and decodes no object past what is left of `session_bytes`,
   though it reads the object's frame up to the compress bound of the object
   limit ([§FS-replica.9](requirements.md#9-the-sender) item 2), not of what is left: an object that decodes
   past what is left is `unit_too_large` for the unit, not a frame cut short
   and taken for `object_mismatch`.
   An object an earlier record names, which home asks for only when it has
   lost it, is sized the same way when home asks for it, with the unit's
   bytes so far. Home
   checks the same as each object header arrives ([§FS-replica.6](requirements.md#6-admission) item 4), and
   refuses as `budget_exceeded` a unit that exceeds only what is left of the
   session's or the day's budget. The second pass streams and hashes again,
   and holds an object's last data frame back until it has checked the
   object's end, so a mismatch aborts the unit before home holds `size`
   bytes of it.
5. Home commits a unit as one append and sends its receipt only after `HEAD`
   is fsynced, otherwise `refused{io_failed}`. A unit that `next`, `bye`,
   `abort`, end of input, the deadline or a refusal cuts short is discarded
   with all its staging; committed units stay, and so do repairs already
   published ([§FS-replica.8](requirements.md#8-repair) item 3). A refusal of one scope ends that scope
   only.
6. The sender checks a receipt's fields and stores it durably before the
   next unit.

### 6. Admission

1. Each record is checked, in this order, before any need or object:
   1. its length is within the session's `max_record_bytes`, the smaller of
      the enrolled and the hello's, else `unit_too_large` and the session ends;
   2. its id, the SHA-256 of its bytes, which every later check and the
      receipt use, is the offer's head when its `seq` is the offer's
      (`record_hash_mismatch`);
   3. its bytes are canonical (`record_noncanonical`);
   4. its schema and kind are known (`protocol_unsupported`);
   5. its shape ([§FS-records.1](requirements.md#1-shape), `record_invalid`);
   6. its `scope` is the pinned id (`scope_mismatch`);
   7. it extends `HEAD`, or the unit's previous record, by `parent` and
      `seq` (`sequence_invalid`);
   8. it is not in the epoch's rejected suffix (`record_rejected`,
      [§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records));
   9. its kind's policy rule (item 2);
   10. its erasure links.
2. Kind rules. A `bind`, `capture` or `loss` needs an allowed, pinned,
   non-null policy: a null one is `record_invalid`, and one the scope's
   `policies` do not list is `policy_unpinned`, naming the offered policy id.
   A `declare`, `erase-intent` or `erase-complete` needs a null policy and
   passes its structural checks, among them that each `erase-complete` links
   to an earlier, uncompleted intent with identical targets, `reason_code`
   and `authority_ref`. A genesis never arrives: home derives an epoch's
   genesis from the pinned id ([§FS-records.3](requirements.md#3-genesis-and-links)). An `observe` has no writer, so
   it is `protocol_unsupported` until one exists. The pin is a tripwire for
   the owner's own edits to a scope file, not provenance: a forger can copy a
   pinned id. [§DF-replica-policy-kinds](docs/decisions/functional/replica-policy-kinds.md#df-replica-policy-kinds-each-record-kind-carries-a-policy-exactly-where-histors-writer-puts-one)
3. Need is paged and computed against the destination vault alone, with no
   cross-scope lookup, deduplication or hardlink
   ([§FS-privacy.2](requirements.md#2-ownership-and-isolation) item 2): scope B naming an object only A holds gets its
   own copy. A page leaves out ids the vault holds, as an `lstat` finds a
   regular file, ids already staged in the unit, effective erasure targets
   and carried ids. Repair ids go only in repair pages ([§FS-replica.8](requirements.md#8-repair)).
4. An object header naming an erased or carried id is refused `erased`
   before any byte is buffered; any other must name an id of the current
   page not yet answered. Before any data frame its size is checked against
   `max_object_bytes` and, with the unit's bytes so far, against
   `session_bytes` (`unit_too_large`, [§FS-replica.5](requirements.md#5-commit-units) item 4), and against what
   is left of the session and day budgets (`budget_exceeded`). A record, once
   item 1's checks pass, is checked the same way by its length, and against
   what is left of the day's `day_records` (`budget_exceeded`). A unit's
   bytes are its records' lengths and the sizes of the objects sent for it.
   A buffer whose hash is not its id is `object_mismatch`, and the unit's
   buffers are removed.
5. Home never decompresses what a peer chose: no receive path decodes zstd
   from the wire, a buffer or the control directory. Objects arrive as
   plaintext, and the append path compresses them ([§FS-objects.1](requirements.md#1-objects)).
6. A commit is one append through the store's admission entry, beside the
   local one, and nothing else writes a replica's `HEAD`. It runs in this
   order, which keeps [§FS-append.1](requirements.md#1-order)'s:
   1. take the vault lock, waiting at most 60 s, else `lock_failed`;
   2. reclaim `tmp/` ([§FS-append.2](requirements.md#2-crashes) item 1);
   3. recheck `HEAD` against the session's view, and rebuild the view and
      rerun the checks if it moved;
   4. check coverage: every object the unit's records name is held, staged
      in the unit, or withheld by an effective erasure of the chain through
      the unit or by the epoch's carried set, else `bytes_missing`;
   5. check tree closure: each tree entry is in its record's `objects`
      ([§FS-records.4](requirements.md#4-arrays)), reading the tree from its buffer or, when the vault
      already holds it, from the vault through the store's bounded reader,
      one entry at a time, each entry at most 64 KiB, and refusing the first
      entry outside the record's `objects` (`record_invalid`), so what
      closure holds is bounded by the record and not by the tree; home
      parses no body;
   6. re-stage each buffer and compare its id;
   7. publish the objects;
   8. publish the records in `seq` order;
   9. publish `HEAD`, last, and fsync it;
   10. update the derived files for each record.

   Every check that does not depend on the re-staged bytes runs before the
   re-stage.
7. The session's view of a scope, the record at each `seq`, the effective
   erasures and the head, is built once from `HEAD`, extended by each
   committed unit, and rechecked under the lock. While the epoch's vault
   does not exist, or has no `HEAD`, the view is its genesis alone, derived
   from the pinned id ([§FS-records.3](requirements.md#3-genesis-and-links)): the first unit's commit makes the vault
   and its genesis, completing whatever is there. When that commit is
   refused it removes what it made and nothing else: `HEAD` first, durably,
   then the vault's directory when the commit created it, or else the
   genesis record it wrote. So a refused or cut unit never leaves a vault
   behind ([§FS-replica.1](requirements.md#1-roles-and-forms) item 4), and a directory that was there before loses
   nothing it held.

### 7. Ledger

1. The ledger is `histor.replica.ledger.v1` lines, canonical and at most
   4 KiB each, appended with `O_APPEND`: one file per epoch vault per UTC
   month, `<tree>/<scope_id>.e<N>.ledger.<YYYY-MM>.jsonl`, and per tree
   `sessions.ledger.<YYYY-MM>.jsonl` for session refusals and the count of
   unenrolled scopes offered. Each file and line is created and written with
   the modes of [§FS-replica.3](requirements.md#3-layout-and-staging) item 5. A file is opened
   `O_NOFOLLOW|O_NONBLOCK` and written only when `fstat` shows a regular
   file; a line that would take it past its cap, the larger of 1 MiB and
   `max_object_bytes` but at most 64 MiB, goes to the month's next file
   instead, its k-th, k from 2, named with `.<k>` before `.jsonl`, such as
   `<tree>/<scope_id>.e<N>.ledger.<YYYY-MM>.2.jsonl`. So no line is dropped
   for its size, and each file stays below the file-size limit of
   `max_object_bytes` plus 1 MiB the site sets, however many sessions a
   peer opens and whatever the cap was. A line is appended after a LF when
   the file does not end in one, so a line a full device cut short never
   joins the next.
2. Each line is `{schema, at, event, ...}`, with `at` its UTC time and
   `event` one of:
   - `offered`, one per offered enrolled scope per session, with the state
     frame's `verdict`, `code` and `head`, the hello's `origin`, the
     origin's last captured head as the sender sent it, or null, and, as
     `sticky` and `fault`, the hello's sticky code and fault id or nulls, so
     the owner reads a sender's sticky fault and its last captured head at
     home, away from the origin;
   - `unit`, one per admitted unit, with its new `head`, its `records`
     count, its `objects` count of the objects sent for it, its `bytes`
     ([§FS-replica.6](requirements.md#6-admission) item 4), the `record_bytes` of its largest record, and
     `half`, whether that record reached half of the session's
     `max_record_bytes`;
   - `repaired`, one per repair batch that replaced an object, with its
     `objects` count;
   - `erase_confirmed`, one per confirmation, with its `intent`;
   - `refused`, one per refusal: in the epoch's file, a `refused` frame that
     names the scope, with its `code`, its typed `detail` and `seq`, the
     first record's of the unit it cut, or null when it cut none; in the
     sessions file, a session refusal with its `code` and `detail`;
   - in the sessions file, `unenrolled`, the `count` of unenrolled scopes a
     hello offered.

   Ids, heads, counts and codes are typed as on the wire
   ([§FS-replica.4](requirements.md#4-protocol) item 1). A line holds no free text, no peer text and no
   unenrolled id or name.
3. It is written outside [§FS-append.1](requirements.md#1-order)'s steps, after `HEAD` and at a scope's
   end, so `HEAD` never depends on it. Day budgets come from the current UTC
   day's lines: the `bytes` and `records` of the `unit` lines in every epoch
   file of the tree for the current month, each of its files read to at
   most 64 MiB, whose `at` falls on that day, read once as the session
   starts, at most 4 KiB a line. Ledger bytes do not count
   against `day_bytes`, and a line that cannot be written leaves the unit or
   the session as it was.
4. The ledger is an untrusted report of sessions: the receiving uid can write
   anything in it. It is never evidence of custody or of complete capture,
   and it is shown apart from the last captured head, the last independently
   checked head and the last signed recovery snapshot.
   [§DF-replica-ledger-is-a-report](docs/decisions/functional/replica-ledger-is-a-report.md#df-replica-ledger-is-a-report-the-homes-ledger-reports-sessions-and-proves-nothing)

### 8. Repair

1. Home asks again for an object that a record at or below its head names
   when the host's repair list names it, whether its file is missing or
   corrupt; an object a unit's own records name is needed by presence
   instead ([§FS-replica.6](requirements.md#6-admission) item 3). The list is
   `<control>/repair/<scope_id>.e<N>`, the canonical JSON
   `{schema: "histor.replica.repair.v1", scope, epoch, ids}`, with at most
   4096 sorted object ids, written by the host's checks, which never list an
   effective erasure target or a carried id. Home decodes no held object to
   find corruption: the host's checks and verify judge soundness.
2. Repair ids go in repair pages. A state frame says `repair: true` only for
   a `send` or `noop` verdict whose list names an id to ask for, and that
   scope's exchange then opens, before any unit, with home's need pages of
   repair ids, each answered with an object frame and its data or with
   `gone`, until home's empty page ([§FS-replica.4](requirements.md#4-protocol) item 4). A scope with no new
   records is repaired this way too. An erased or carried id is never asked
   for: home leaves one the list names out of its pages, and refuses an
   object frame for one `erased` before any byte is buffered or the store is
   called. A `gone` replaces nothing. The sender has judged every state frame
   before the first repair page, and it judges every repair id, and serves
   one only, as [§FS-replica.9](requirements.md#9-the-sender) item 5 says. For a scope it refuses, one whose
   state frame it judged a failure there included, or while the scope or its
   organization is sticky ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6), it sends no object byte: it
   answers each repair id `gone` once it has judged it, and a request that
   item 5 forbids there still ends the session as an organization fault.
3. Each replacement is hashed, re-staged and published in place of the
   missing or corrupt copy under the bounded lock, through the store's
   repair entry, as soon as its data is complete. It appends no record and
   waits for no unit's commit, so it stays when a later unit of the session
   is cut. A scope's repair pages in one session are its batch, and a batch
   that replaced an object writes one `repaired` ledger line, a batch the
   session's limits cut included. A replacement is held to
   `max_object_bytes` alone and counts against neither the session's nor
   the day's budgets: it replaces an object a record at or below home's head
   already names, so it adds no held bytes, and the host's list, not the
   peer, bounds how many are asked for.

### 9. The sender

1. **Configuration.** `histor.sender.v1` is a root-installed TOML file whose
   `schema` is `"histor.sender.v1"`, with `organization`, 1 to 64 characters
   of `[a-z0-9-]` and the same as its home entry's; `origin_uid`, an integer;
   `state`, an absolute path; `hold`, a DURATION ([§FS-replica.1](requirements.md#1-roles-and-forms) item 5);
   `max_record_bytes` and `max_object_bytes`, integers; `ack_verifier` and
   `control_verifier`, each a `<program>@sha256:<64hex>` run as
   [§FS-replica.2](requirements.md#2-enrollment) item 4 says; and `[[scope]]` rows of `name`, `id`, the full
   32-hex id, and `vault`, an absolute path; at most 256 rows, no two with
   one `name` or one `id`. The file is opened `O_NOFOLLOW|O_NONBLOCK`, must
   be a regular file by `fstat` and is read capped at 1 MiB; one that cannot
   be read, or an unknown or missing key, is `usage`. `hold` is optional, `24h` when absent, and at least 24 h; a smaller one is
   `usage`. `--scope NAME` selects a row: an unknown name is `scope_unknown`,
   exit 2 ([§FS-cli.3](requirements.md#3-which-scopes-a-call-may-see) item 5), and `--store` is `usage`. A vault whose genesis
   differs from its row's `id` is `identity_conflict` for that scope only. A
   synthetic configuration:

   ```toml
   schema = "histor.sender.v1"
   organization = "demo"
   origin_uid = 1000
   state = "/var/lib/replica-sender-demo/state"
   hold = "48h"
   max_record_bytes = 1048576
   max_object_bytes = 268435456
   ack_verifier = "/usr/local/libexec/demo-ack-verify@sha256:3333333333333333333333333333333333333333333333333333333333333333"
   control_verifier = "/usr/local/libexec/demo-control-verify@sha256:2222222222222222222222222222222222222222222222222222222222222222"

   [[scope]]
   name = "work"
   id = "0123456789abcdef0123456789abcdef"
   vault = "/home/alice/.local/share/histor/work"
   ```
2. **Opening origin files.** Each file is opened `O_NOFOLLOW|O_NONBLOCK`;
   then `fstat` must show a regular file owned by `origin_uid` with one link;
   then a capped read is hashed. The caps are 80 bytes for `HEAD`, 32 for
   `VAULT_FORMAT`, `max_record_bytes` for a record, and for an object, in
   both passes, the compress bound of the object limit, however few of its
   bytes a decode may yield ([§FS-replica.5](requirements.md#5-commit-units) item 4). An object decodes
   through a bounded decoder: exactly one zstd frame, no dictionary, no
   trailing bytes, a window log of at most 27, at most `max_object_bytes`
   decoded, and a hash equal to its id. A refused
   open is `origin_file_refused` with its `case`, reported and never skipped.
   So is, with a null `detail`, a chain the sender cannot read: a vault file
   that is absent where the chain needs it or fails to read, a
   `VAULT_FORMAT` other than the supported one, a `HEAD` that names no
   record, a record that fails its checks, or a walk whose `seq` skips or
   that does not end at genesis.
   The sender never takes a vault's lock and never writes in a vault. This
   gives neither path containment nor provenance: a symlinked parent
   directory passes, and what is read must still hash to the id a record
   names. The decoder is the sender's own exposure: as the protected
   identity, it decodes bytes an agent may have written, before their hash is
   checked ([§DA-replica-transport](docs/decisions/architectural/replica-transport.md#da-replica-transport-an-ssh-forced-command-per-connection-plaintext-objects-and-checks-outside-the-guest)).
3. **Observations and the hold.** Each run first records, durably and before
   the transport starts, an observation `(seq, head, first_seen)` of each
   configured scope whose chain it can read: the cut's head and the time the
   sender first saw it, a head already observed keeping its `first_seen`. A
   run whose transport then fails to start, or fails early, has still started
   the clock and checked ancestry (item 4). The eligible head is the newest
   observation past genesis older than the hold; record times are never read,
   and a `first_seen` in the future has not elapsed. A unit is eligible only
   when every record in it has passed the hold, an erasure's extension
   included ([§FS-replica.5](requirements.md#5-commit-units) item 1): a unit that would pass the offer waits.
   `--hold` replaces the configuration's `hold` for the run; below 24 h, 0
   included, it is accepted only when stdin is a terminal, and the run logs
   the hold it applied (item 6); otherwise it is `usage`.
   [§DF-replica-hold](docs/decisions/functional/replica-hold.md#df-replica-hold-new-records-wait-a-day-from-the-senders-first-sight-of-them)
4. **Rewritten history.** The sender walks from the new `HEAD` down to its
   lowest retained observation. Every retained observation and the receipt
   must still be on the chain; otherwise the scope refuses with
   `origin_rewritten`, before the transport starts, and the code sticks to
   the scope ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6), in place of a `replica_home_regressed` it
   holds, so the rewrite is said. Its detail is `truncated` when every
   head the chain lost lies past the cut's `seq`, so the chain was only cut
   short, and null when one lies at or below it: a fork, of equal length or
   longer. A `HEAD` read again during the session that left the cut's chain
   ([§FS-replica.5](requirements.md#5-commit-units) item 2) is `origin_rewritten` too, and sticks the same
   way. The cut is observed even then, and nothing is pruned. Otherwise the
   sender prunes observations at or below the receipt. Rewritten or not,
   past 4096 it merges the oldest adjacent pair, keeping the later head and
   the later `first_seen`, so it never stores more observations than it
   reads back (item 6). A merge drops the older head whether or not the
   chain still holds it: past 4096 heads observed while the scope is
   rewritten, the oldest off the chain are kept no longer, nor moved to
   evidence when an epoch is accepted ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 3), and the scope's
   sticky code, kept in its state, still says the rewrite. A fork made and undone between two runs is not seen, and neither is a
   history substituted before the sender's first observation of a scope: an
   origin already rewritten then shows a consistent chain, and the first
   observation trusts it.
5. **Home's answers.** The sender judges each state frame against its own
   chain at the cut, in this order. A home `head` below the stored receipt's
   `seq`, or null while there is a receipt, is `replica_home_regressed`. A
   `diverged` verdict, or a `head` at or below the origin's head at the cut
   whose record is not the origin's at its `seq`, is `replica_diverged`. A
   `head` past the offer, or past genesis while the offer is null, is
   `replica_behind`, a `head` past the origin's head among them: home holds
   records the origin lacks or the hold has not released. A `head` past the
   receipt, at or below the offer and on the origin's chain, is a lost
   receipt: the sender stores it as its receipt and sends from it whatever
   the hold has released past it. So home's word never moves the receipt
   past the offer.

   The receipted range is the records of the chain at the cut at or below the
   receipt's `seq`. Home may ask, in a unit's need pages, only for objects
   the unit's records name, never for a carried id, and is answered `gone`
   for one the unit's own erasure withholds; one record's pages name an id
   once, and a later record's pages may ask again for an id answered `gone`,
   which home did not stage, but never for one served. In repair pages home
   may ask only for objects a record of the receipted range names, at most
   4096 ids in one scope's pages, the repair list's cap ([§FS-replica.8](requirements.md#8-repair)
   item 1); and never for held bytes, objects that only records past the
   offer name, for a target of an erasure in the receipted range, or for a
   carried id. Any other request, or a frame outside the protocol, is
   `replica_refused` with detail `protocol_violation`, unless the scope has
   its own sticky code, which it keeps ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6), and the
   session ends, though home's refusal of a scope the sender left before home's empty page,
   read late, is no such frame ([§FS-replica.4](requirements.md#4-protocol) item 4);
   a code the sender does not know, or one only the sender judges
   (`replica_behind`, `replica_diverged`, `replica_home_regressed`,
   `origin_rewritten`, `origin_file_refused`, `transport_failed`, `usage`,
   `scope_unknown` or `selector_invalid`), is reported as `replica_refused`,
   so home's word never makes a scope `rewritten` or `regressed`. A repair
   id that an erasure of the sender's chain past the receipt withholds, an
   intent alone included, is answered `gone`, never with data: home cannot
   know that erasure yet, and the sender computes the erasures afresh from
   the cut and re-reads `HEAD` before each repair object, as before a unit's
   ([§FS-replica.5](requirements.md#5-commit-units) item 2). Home's bytes are never echoed.

   A repair id the sender serves is sized and opened before its object
   header. One it cannot read there is answered `gone` and ends the scope
   with the read's code, as a unit's object would ([§FS-replica.5](requirements.md#5-commit-units) items 2 and
   4), unless a new erasure withholds it. A read that fails after the header
   has no frame that withdraws the object, so the sender ends the session
   there: the scope ends with the read's code, or `transport_failed` when a
   new erasure explains it, and each scope not yet ended with
   `transport_failed`.

   For a scope it refuses or holds sticky, the sender serves no repair id
   ([§FS-replica.8](requirements.md#8-repair) item 2) but judges each one the same way, with one
   exception: an id outside the receipted range that is neither held, nor
   the target of an erasure in that range, nor carried is answered `gone` and
   is no fault, since home's own chain may name it. A scope whose chain at
   the cut the sender cannot read, whose genesis is not its configured id,
   or whose origin it holds rewritten (item 4), whether this run found it so
   or its stored code says so, and whatever code the scope ends with, is
   judged by its carried set alone: a rewritten chain says nothing of what
   home holds, and whoever rewrote it could otherwise make home's honest
   request look forbidden.
6. **State.** The state directory lies outside any home directory, is owned
   by the sender's uid with mode 0755 and files 0644, and is refused when
   group- or world-writable; no key is ever in it. It holds:
   - `scopes/<id>/state.json`, `histor.sender-state.v1`: `epoch`, the
     accepted epoch; `receipt`, a head or null; `sticky`, null or the
     scope's own sticky `{code}`, `origin_rewritten` or
     `replica_home_regressed`; `intents`, each erase-intent a receipt
     covered, as `{epoch, intent, targets_digest, sent_at, ack}`, stored
     with that receipt, a lost one taken up included, `epoch` the accepted
     epoch and `sent_at` the UTC time it was stored, and with `ack`
     null until a verified acknowledgement and then `{snapshot, verified_at}`;
     `echo`, the `{epoch, intent}` of each verified acknowledgement the next
     hello echoes ([§FS-replica.10](requirements.md#10-erasure-at-home) item 6); `rejected`, the `{epoch, intent, why}`
     of each acknowledgement the last session relayed and did not pass, at
     most 256, `why` being `signature`, `binding` or `not_run`
     ([§FS-replica.10](requirements.md#10-erasure-at-home) item 6); and `capacity`,
     `{record_bytes, policy}`, the largest record sent, `"0"` before any, and
     the policy id home last refused as unpinned, or null;
   - `scopes/<id>/observations.json`, the observations of item 3: a
     canonical JSON array of `{seq, head, first_seen}`, in the order first
     seen, at most 4096; and `scopes/<id>/evidence/`, the observations and records an accepted epoch
     moved aside ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 3): `e<N>.state.json`, the state epoch `N`
     ended with, `e<N>.observations.json`, its observations that are off the
     chain at the cut, and `e<N>.epoch.json` and its `.sig`, the record epoch
     `N` was accepted with, each written once and never replaced;
   - `scopes/<id>/epoch.json` and its `.sig`, the accepted epoch's control
     record, whose `carried` is the scope's carried set, empty while there is
     none;
   - `faults.json` while the organization is sticky: the canonical fault
     entries recorded since it went sticky, oldest first, each
     `{organization, cause, scope, epoch, at, prior}`, where `cause` is
     `request`, a request item 5 forbids, `ack`, an acknowledgement whose
     signature its verifier rejected, or `control`, a control record whose
     signature its verifier rejected or that failed its bindings, and `prior`
     is the fault id of the entry before it, null for the first; an entry's
     SHA-256 is its fault id, and the last entry's is the organization's
     `fault` ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6);
   - `log.jsonl`, one canonical line per scope per run, `{at, hold, result}`:
     the run's start, the hold it applied as a DURATION, `0` included, and
     the `histor.replica.result.v1` it reached;
   - `rotation`, the 32-hex id of the scope the next run offers first, so a
     scope that fills a session does not starve those after it;
   - `verify/statement.json` and `verify/statement.json.sig`, the private
     copy of a relayed statement, replaced by the next one, on which its
     verifier runs ([§FS-replica.2](requirements.md#2-enrollment) item 4).

   Send creates the state directory when it is absent, and refuses as
   `usage`, before any scope, one that is not a directory, that another uid
   owns, or that is group- or world-writable; where it lies is the site's to
   check. Every directory it creates is set to mode 0755 and every file it
   writes to 0644, whatever the umask, by a `chmod` once it is made. Every
   write is a temporary file, fsync, rename and directory fsync, and
   `log.jsonl` is appended with `O_APPEND`, after a LF when the file does
   not end in one, as a ledger is ([§FS-replica.7](requirements.md#7-ledger) item 1), so a line a full
   device or a kill cut short never joins the next run's first line and
   hides that scope's `last` run (item 9). A `state.json` is read back
   capped at 16 MiB, and one that would pass the cap is not written: that
   store fails as a failed write does, so the sender never stores a state
   it cannot read. A flock on `<state>/lock` makes a
   second run `lock_failed`; a `lock` that is not a regular file the
   sender's uid owns, or that cannot be opened, is `usage`.
7. **Output.** Send prints one `histor.replica.result.v1` per scope,
   `{schema, scope, epoch, status, code, detail, receipt, eligible, units, erased_in_flight, acks_rejected}`:
   - `status` is `sent` (a unit was committed and its receipt stored), `noop`
     (home holds the offer and the origin has no record past it), `held` (no
     unit was committed and the origin has records past what home holds that
     wait: none has passed the hold, or the one unit left passes the offer or
     waits on an erasure past it, [§FS-replica.5](requirements.md#5-commit-units) item 2), `rewritten`, `regressed`, `refused` (any other
     refusal, an unreadable vault included) or `failed` (`transport_failed`,
     `lock_failed` or `io_failed`, retried next run);
   - `code` is null for `sent`, `noop` and `held`, the error code otherwise;
     `detail` is typed, never text: null, the string `truncated`, or
     `protocol_violation` for a home that broke the protocol, or an object of
     one field, a `limit` of `record`, `object` or `unit`, a `case` of
     `fifo`, `symlink`, `hardlink`, `owner` or `type`, or the `policy` id
     home refused as unpinned;
   - `receipt` and `eligible` are `{seq, head}` or null, and the counts are
     integers.

   The process exits 0 only if every scope is `sent`, `noop` or `held`, and 1
   otherwise; `--via` uses stdout and stderr as [§FS-cli.5](requirements.md#5-the-store-is-never-silent-about-a-change) item 2 says.
   `--stdio` prints no envelope: its outcome goes to the state log, and one
   `histor.error.v1` to stderr when it fails, with the code of the first
   scope that did not end `sent`, `noop` or `held`.
8. **Time.** `transport_failed` covers a transport that cannot start, ends
   early or makes no progress for 120 s, and the session's 3 h deadline.
   Transport failures are never sticky. Home refuses a session before it
   reads a frame and then exits ([§FS-replica.2](requirements.md#2-enrollment) item 5, [§FS-replica.13](requirements.md#13-limits-and-suspension) item 1), so a
   write may fail with home's answer already sent: after a write that
   fails, the sender reads what home sent until its end, within the same
   limits, and a scope-less `refused` frame among it ends the session with
   home's code, never `transport_failed`, however the two processes were
   scheduled. A verifier the sender runs within a session, a resume's
   included, that has not exited when the session's stall or deadline comes
   is killed and counts as one that never ran ([§FS-replica.2](requirements.md#2-enrollment) item 4), so it
   holds neither the session nor the state directory's lock past them.
9. **Status.** `replica status` is local, and allowed under `--offline`. It
   reads the configuration as send does (item 1), then the state directory
   without its lock, creating and writing nothing, and each scope's origin
   `HEAD` and head record through the opener of item 2; it starts no
   transport. A state directory that does not exist shows every scope as a
   sender that never ran; one that is not a directory, or that is group- or
   world-writable, is `usage`, and a state file that cannot be read or
   decoded is `io_failed`, exit 1. Per scope it prints one
   `histor.replica.status.v1`,
   `{schema, scope, epoch, origin, observed, eligible, next, regression_evidence, last, sticky, fault, faults, intents, rejected, record_bytes, max_record_bytes, capacity_flagged, gap, policy}`:
   - `origin`, the origin's head `{seq, head}`, null when it cannot be read;
   - `observed`, the newest observation `{seq, head, first_seen}`;
     `eligible`, the eligible head under the configuration's hold now; and
     `next`, the oldest observation past both the eligible head and the
     stored receipt that has not passed it, `{seq, head, at}` with `at` the
     time it does, null when that time falls past the year 9999, which no
     canonical time writes ([§FS-canonical-json.4](requirements.md#4-times)),
     so a record an attended run sent under a shorter hold (item 3) is never
     shown waiting; each null when there is none;
   - `regression_evidence`, the stored receipt `{seq, head}`: evidence
     against a home that answers below it, never evidence of what home
     holds;
   - `last`, the last run's `{at, status, code}` for the scope, from
     `log.jsonl`;
   - `sticky`, the scope's own code; `fault`, the organization's fault id;
     and `faults`, the organization's fault entries, each with its `id`;
   - `intents`, the erasures ([§FS-replica.10](requirements.md#10-erasure-at-home)): `pending`, each intent with no
     verified acknowledgement, `{epoch, intent, sent_at, age}`, `age` the
     whole seconds since `sent_at`, `"0"` for a time in the future; and
     `acknowledged`, each acknowledged one,
     `{epoch, intent, snapshot, verified_at, attests}`, `attests` being
     `live_removal_only`, since an acknowledgement attests live removal
     only; and `rejected`, the acknowledgements the last session rejected,
     by epoch, intent and why, as stored;
   - `record_bytes`, the largest record sent, against `max_record_bytes`,
     with `capacity_flagged` true at half or more;
   - `gap`, the custody gap `{records, since}`: the count of records the
     origin holds past the receipt, null when its head cannot be read, and
     the `first_seen` of the oldest observation past the receipt;
   - `policy`, the policy id home last refused as unpinned.

   It shows ids, times, counts and codes only, never a byte of a record or
   of what home sent, and exits 0.
10. **The origin's own custody.** `keep`, `hook` and a disposal never read the
    sender's state: the local receipt is enough for disposal
    ([§FS-workspace](requirements.md#fs-workspace-a-workspace-is-deleted-only-after-its-custody)), and an origin vault is the same with or without a sender.

### 10. Erasure at home

1. An erasure that arrives in an admitted unit withholds its targets from
   every home reader at once ([§FS-erase.2](requirements.md#2-sequence) step 3). Home never deletes the
   bytes itself: receive deletes nothing outside refusal cleanup and the
   reclaim of `tmp/`. Verify reports bytes still held as `erased_present`
   ([§FS-verify.3](requirements.md#3-findings)).
2. `erase-confirm SCOPE_ID EPOCH INTENT` runs at home, as the receiving uid,
   after the owner's decision, which the host authenticates and records
   ([§FS-privacy.3](requirements.md#3-what-histor-never-takes) condition 4); histor does not verify that decision. SCOPE_ID
   is the full 32-hex scope id, EPOCH a decimal epoch of at least 1 and
   INTENT the 64-hex id of an `erase-intent` record; anything else is
   `usage`, exit 2, and so are the global `--scope` and `--store`, and a
   umask that masks any bit of 0750, as for receive ([§FS-replica.1](requirements.md#1-roles-and-forms)
   item 2). It reads the enrollment as receive does, `--enrollment`
   and the file guard included, takes the entry whose `uid` is its own,
   retired or not, since retiring a machine ends its sessions and not the
   owner's erasures ([§FS-replica.2](requirements.md#2-enrollment) item 5), and that entry's row whose `id`
   is SCOPE_ID, and opens
   `<tree>/<SCOPE_ID>.e<EPOCH>/`, live or frozen. No such entry or row, or
   an EPOCH that is neither the row's `epoch` nor one of its `frozen`, is
   `scope_forbidden`; a path there that is not a vault's directory, a
   symlink included, is `scope_unknown`; and a vault whose genesis is not
   SCOPE_ID is `identity_conflict`; each exits 1 and deletes nothing
   ([§FS-replica.1](requirements.md#1-roles-and-forms) item 3). Under the vault lock, waited for as admission
   waits ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 1), it deletes exactly the intent's target
   files in that epoch, counting a file already gone as done. It writes no
   record and leaves `HEAD`, `refs/` and `index/` as they were. An INTENT
   that is no erase-intent of the chain `HEAD` reaches in that epoch is
   `selector_invalid`, exit 2; each target of one is an effective erasure
   target of that chain, so the intent is all there is to check. A run that
   deleted every target writes one
   `erase_confirmed` ledger line and prints, as a call that changed the
   store does ([§FS-cli.5](requirements.md#5-the-store-is-never-silent-about-a-change) item 1), a `histor.result.v1` whose `status` is `noop`,
   whose `record` is the intent and which has no item; a file it cannot
   delete is `io_failed`, exit 1, after that result when an earlier one was
   deleted. A rerun finds the files gone and changes nothing in the vault,
   so it completes a run cut short after a deletion, and writes its own line.
3. An intent's `targets_digest` is `sha256:` and the lowercase hex SHA-256 of
   the canonical JSON bytes of its sorted `erasure.targets` array.
4. The acknowledgement is `histor.ack.v1`,
   `{schema, scope, epoch, intent, targets_digest, milestone, snapshot}` with
   `milestone` `"live_removed"` and `snapshot` the host's name for the
   snapshot its checks saw the targets gone from, 1 to 255 characters of
   `[A-Za-z0-9._:@/-]`, which histor shows and never interprets. It is
   signed by the host's signer under namespace `histor-ack` and placed with
   its `.sig` at
   `<control>/acks/<scope_id>.e<N>.<intent hex>.json`. It attests that the
   live replica no longer holds the targets, not that snapshots or backups
   have expired. The host removes an acknowledgement only on the owner's
   decision, such as one the sender's status shows rejected
   ([§FS-replica.9](requirements.md#9-the-sender) item 9).
5. Home relays each acknowledgement of a live or frozen epoch, with its
   signature, verbatim in the matching scope's state frame until a hello
   echoes it or the host removes it ([§FS-replica.4](requirements.md#4-protocol) item 3), and appends each echoed
   intent id, one 64-hex id a line, to the `<scope_id>.e<N>.acked` of the
   acknowledgement's epoch N, whose acknowledgements it relays no more. It
   never verifies, makes or acts on one, so one the sender never passes is
   relayed in every session until the host removes it. Once it has read the
   hello, and before its first state frame, home appends each echoed id of
   an enrolled row's live or frozen epoch that the epoch's `.acked` does not
   list yet, `O_APPEND` with the modes of [§FS-replica.3](requirements.md#3-layout-and-staging) item 5, and fsyncs
   it; a line that would take the file past a ledger file's cap
   ([§FS-replica.7](requirements.md#7-ledger) item 1) is not written, and its acknowledgement is relayed
   again. It then lists `<control>/acks/` once, looking at no more than
   65536 names, and passes over a name not of the form
   `<scope_id>.e<N>.<intent hex>.json`, of a scope the hello does not offer
   or an epoch neither live nor frozen, or of an intent the epoch's `.acked`
   lists. It reads at most 1024 of the rest in the session, each with its
   `.sig` ([§FS-replica.3](requirements.md#3-layout-and-staging) item 6), as it fills the state frames in the order the
   hello offers the scopes: each frame carries its own scope's in the order
   of their names while the frame stays within its cap, and the next frame
   takes what the session has left. The sender's rotation
   ([§FS-replica.9](requirements.md#9-the-sender) item 6) so gives each scope the first share in turn, and
   one scope's acknowledgements that never pass do not hold back another's
   for good. An
   `.acked` is read a line at a time to the same cap, and only for the ids
   home is about to relay or append. The organization's resume record,
   read the same way, goes in the session's first state frame
   ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6).
6. The sender writes the statement and signature privately in its state
   directory ([§FS-replica.9](requirements.md#9-the-sender) item 6) and runs `ack_verifier` on them as
   [§FS-replica.2](requirements.md#2-enrollment) item 4 says; a statement it cannot write there is one
   whose verifier never ran. It verifies a session's acknowledgements within
   60 s together, half the 120 s home waits for progress ([§FS-replica.13](requirements.md#13-limits-and-suspension)
   item 1): a verifier still running when they are spent is stopped, and
   its statement, like each after it, is one whose verifier never ran; so is
   every one of a session whose verifier's bytes differ from its pin, which
   the sender checks once, before it writes any. State frames that relay
   more than 1024 acknowledgements in one session together are a frame
   outside the protocol ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 4, [§FS-replica.9](requirements.md#9-the-sender) item 5), found
   before any is verified. It then requires the exact shape, canonical
   JSON whose `schema` is `"histor.ack.v1"`, whose `scope`, `epoch` and
   `intent` are a scope id, an epoch id and a record id as the wire types
   them ([§FS-replica.4](requirements.md#4-protocol) item 1), and whose `targets_digest` and `snapshot`
   have the forms of items 3 and 4; then
   its configured scope id, an entry of its `intents` with the statement's
   `epoch` and `intent`, which a receipt of that epoch covered, the entry's
   `targets_digest` and the `live_removed` milestone, and stores the
   acknowledgement in that entry, keyed by epoch and intent, before it
   echoes it. Anything else is neither counted nor echoed, adds to
   `acks_rejected` and, when its `epoch` and `intent` parse, joins the
   scope's `rejected` list, which each state frame of the scope replaces,
   with why: `signature` when the verifier rejected
   it, which is also an organization fault ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6), one the
   sender records before any scope's unit, and a fault it cannot record
   ends every scope it has not ended `io_failed`;
   `not_run` when the verifier never ran ([§FS-replica.2](requirements.md#2-enrollment) item 4); and
   `binding` for any other failure. Neither of the last two is a fault, and
   nothing retires a rejected acknowledgement on its own: a failed binding
   can pass later, once a receipt covers its intent, so it stays relayed
   until the owner has the host remove it (item 4). Each acknowledgement that
   passes, one it stored before included, joins the scope's `echo` list
   ([§FS-replica.9](requirements.md#9-the-sender) item 6). The next hello echoes the lists' entries, at most
   1024, and an entry leaves its list once the sender has read and judged
   every state frame answering a hello that carries it, frames home sends
   only after it has appended the entry (item 5). So the rest wait for a
   later hello, one a session carried that home refused, or that broke
   before then, is echoed again, and so is one home relays again. An
   acknowledgement of a frozen epoch binds to that epoch's entry, since
   accepting a new epoch keeps `intents`. An intent whose targets are
   all carried into a new epoch is not held by it: the sender takes no entry
   for it at that epoch, however far back the epoch's first receipt reaches,
   so it is never pending there, and status shows the old epoch's
   acknowledgement. [§DF-replica-signed-ack](docs/decisions/functional/replica-signed-ack.md#df-replica-signed-ack-an-erasure-reaches-home-only-by-a-signed-acknowledgement-the-sender-verifies)

### 11. Recovery epochs and control records

The owner signs a protected epoch control record binding scope, old epoch and
its last signed head, the sender's receipted head, the selected
corrected-origin head, the new epoch and endpoint, the rejected suffix ids and
the cumulative carried set; the sender verifies and explicitly accepts it
before moving its regression or `origin_rewritten` state. An ordinary session
cannot reset protected observations or receipts. Freeze the old vault and
witness. The new epoch is a separate vault with its own endpoint. Every
endpoint stays linear and monotonic and no old HEAD is rewound. The carried set
is the union of every inherited carried set and every effective erasure target
accepted in every earlier epoch, including suspect home-only suffixes. Every
later epoch inherits it, even if the intervening chain never names a target.
Carried bytes are never requested, admitted, repaired, stored or served;
readers, dependency checks and the audit treat them as erased by the
authenticated control; all other dependencies must be complete. Ordinary reads
are allowed through the independently checked head. Home appends no invented
record. Old withheld bytes stay reachable only through the owner's separate
forensic `erase-review` authority. [§DF-replica-epochs](docs/decisions/functional/replica-epochs.md#df-replica-epochs-recovery-opens-a-new-epoch-and-erasures-carry-forward)

1. The control record is `histor.epoch.v1`,
   `{schema, scope, old_epoch, old_head, receipted, corrected, epoch, endpoint, rejected, carried}`:
   heads are `{seq, head}`, `rejected` holds sorted record ids and `carried`
   sorted object ids. `endpoint` names the new epoch's witness endpoint, the
   name the site's signer gives its witness file, 1 to 255 characters of
   `[A-Za-z0-9._-]`, which histor binds and shows and never opens. The record
   is signed under namespace `histor-control` and checked with the pinned
   `control_verifier` ([§FS-replica.2](requirements.md#2-enrollment) item 4). It lives in the receiver's
   control mount at `<control>/epochs/<scope_id>.e<N>.json` with its `.sig`,
   and for a reader as `epoch.json` and `epoch.json.sig` in the epoch
   directory ([§FS-scope-file.3](requirements.md#3-keys) item 6), the same signed bytes. Every epoch has
   one, the first included: epoch 1's has `old_epoch`, `old_head`,
   `receipted` and `corrected` null and `rejected` empty, and its `carried`
   is empty but at a home re-enrolled from an epoch package
   ([§FS-restore.6](requirements.md#6-scope-images)), whose carried set it carries forward.
2. Home admits only into the live epoch and never opens a frozen one for
   writing. Before it creates a new epoch's vault, on the first admission,
   it requires the signature, the enrolled scope and epoch, and a carried set
   holding the previous control's set and every effective erasure target of
   every earlier epoch vault of the scope in the tree, the suspect home-only
   suffix included: only home holds that suffix. A hello on another epoch is
   `epoch_unaccepted`, with the control attached; a record in `rejected` is
   `record_rejected`. A missing or invalid control is
   `epoch_control_invalid`, and refuses admission, repair and reads; nothing
   falls back to the chain alone. So is a hello of the live epoch whose
   `control` ([§FS-replica.4](requirements.md#4-protocol) item 2) is not the SHA-256 of the live control's
   bytes, or, on epoch 1, not null: home admits and repairs under no record
   but the one the sender accepted, and relays none to it. Every session
   checks the live epoch's control of each offered scope before its state
   frame: the record must parse as `histor.epoch.v1` and name the enrolled
   scope and epoch, an epoch 1's as item 1 says, and home judges and relays
   only bytes it read identically before and after the verifier ran. While the live epoch's
   vault holds no record past genesis, that check takes in the carried set,
   before the epoch is compared: the previous epoch's control,
   `<control>/epochs/<scope_id>.e<N-1>.json`, is checked as the live one is,
   and every epoch vault of the scope in the tree below the live one is read
   without its lock and never opened for writing. An earlier vault with no
   `HEAD` counts as empty only while its records are at most its genesis,
   what a first commit that crashed or was refused leaves
   ([§FS-replica.6](requirements.md#6-admission) item 7); one holding any other record, or whose `HEAD`
   cannot be told absent, is a chain home cannot read. A previous control home
   cannot check, an earlier vault whose chain it cannot read, or a target the
   carried set lacks is `epoch_control_invalid`, so a control whose carried
   set falls short is never relayed, on the live epoch or any other. Receive
   publishes no witness.
3. The sender checks the signature with `control_verifier`, that `scope` is
   its own, `old_epoch` its accepted epoch, `receipted` its stored receipt,
   `corrected` on its current chain and `epoch` one past `old_epoch`; that no
   `rejected` id is on its chain at or below `corrected`; and that `carried`
   holds its previous carried set and every effective erasure target of its
   chain through the receipt, the targets of the erase-intents of the
   receipted range ([§FS-replica.9](requirements.md#9-the-sender) item 5). Its chain is the one at the cut,
   and a null `corrected` is on none. A chain that no longer holds the
   receipt, the origin rewritten under it, does not say by `seq` which of
   its records home received, wherever `corrected` lies: there the targets
   `carried` must hold are those of each erase-intent of the chain that a
   receipt of the accepted epoch covered, an entry of `intents`
   ([§FS-replica.9](requirements.md#9-the-sender) item 6), wherever it sits. Another erase-intent of the
   chain may never have reached home, and an erasure home received that the
   chain no longer holds is in home's frozen vault, which home holds the
   carried set to (item 2). It then accepts in band, with no command, in
   one durable transition: the new epoch, a cleared receipt,
   off-chain observations moved to evidence, sticky codes cleared, the
   carried set adopted, `intents` kept with their epochs, and the record
   kept. The new state file is that transition's commit point: the evidence,
   the record and the observations are written before it, so a crash leaves
   the old epoch in force and the record, relayed again, is accepted again.
   The scope then ends `refused` with `epoch_unaccepted`, its result naming
   the new epoch and a null receipt: its hello offered the old epoch, so the
   next run offers the new one from genesis. The owner's signature is the
   explicit act. A failed check changes nothing and is an organization
   fault. A `control_verifier` that never ran ([§FS-replica.2](requirements.md#2-enrollment) item 4) checks
   nothing: the record is not accepted, changes nothing and is no fault, and
   the scope ends `refused` with `epoch_unaccepted`. Nor does a scope whose
   chain at the cut the sender cannot read judge a control: nothing changes
   and it is no fault. A refused record leaves the sender nothing but its
   fault, keyed to its cause, the scope and the accepted epoch
   ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6), so the record home relays next for the same
   epoch, which the owner's tool may have put in its place ([§FS-replica.12](requirements.md#12-outside-evidence)
   item 1), is judged afresh, in the session that carries the owner's resume
   too, after the resume is read. Until the sender accepts a record of the
   live epoch, its hello offers the frozen one and nothing is admitted in
   the live epoch, since home admits only on a hello of it (item 2): that is
   the one window in which a live epoch's record is replaced, and whatever
   record is then in place is judged afresh, whether or not one was refused
   before. Home cannot see the window close, since the sender accepts in
   band and the live epoch's vault is made only by a later run, so the
   hello holds a replacement to it: the sender keeps the record it accepted
   and its hello names it, and a live epoch whose record was replaced
   since, before its vault exists or after, is refused
   `epoch_control_invalid` (item 2), admitting and repairing nothing, until
   that record is back in place. Home relays no record of the epoch a hello
   offers, and one relayed for an epoch the sender has accepted fails
   `old_epoch`, a fault that changes nothing.
4. Only an accepted epoch record clears `origin_rewritten` or
   `replica_home_regressed`.
5. A reader learns that a vault is a replica epoch from its scope file's
   `[replica]` table ([§FS-scope-file.3](requirements.md#3-keys) item 6). It verifies the control, in the
   epoch directory `control` names, from local bytes with the pinned verifier
   before any read, and every reader then treats a carried target as erased,
   "per the epoch's control record". It reads `epoch.json` and its `.sig`
   once through the safe opener ([§FS-replica.9](requirements.md#9-the-sender) item 2), writes those bytes to
   a private copy, in a fresh directory only its owner may open under the
   system's temporary directory and removed afterwards, runs the verifier in
   its own environment on that copy, never on the epoch directory, and
   parses exactly the bytes it verified. It holds the record to the scope
   file's `scope_id` and to the `epoch` its `[replica]` table pins, so a
   genuine record of another epoch of the scope does not pass; a missing or
   invalid control refuses the read `epoch_control_invalid`, exit 1. A read
   that resolves its scope among several authorized ones refuses so too when
   any of them is such an epoch, rather than answer from the others. A read
   of a carried target is refused `erased`, as a read of an erased one is.
   `erase` alone decides "already erased" from the chain's own intents, so a
   carried target the chain references stays natively erasable.
6. `--store` alone is not a replica read: it reads the chain alone, without
   the epoch's control, so it is no evidence about a replica epoch, and a
   carried target that a record references makes its verify fail.
7. Two synthetic cases. In scope `demo`, X is named at seq 5, a suspect
   intent at seq 10 erases it, and the corrected origin ends at 9: epoch 2
   admits 1-9 and then the new 10 and 11 without X, and `show object:X`
   answers erased. If X appears only in a suspect 10-11, epoch 2 reads
   through 9, and an epoch 3 whose sender offers a record naming X never
   requests X.

### 12. Outside evidence

The host checkpoint is an independent witness against the agents, the origin
and receiving identities and the guest only while none of them can read, use
or alter its key, or alter its pinned verifier, epoch/endpoint selection or
retained state, or exercise host administration. It is not independent of the
home host's administrator. The sender's protected observed and receipted heads
supply separate regression evidence against the home's host; they cannot prove
that a hostile home still retains the bytes. Laptop witness publication
remains off.

1. The watch that checks an identified snapshot, the signer of its
   checkpoints and the guard that writes suspensions and repair lists are site
   programs, not histor's. So is the owner's tool that removes or replaces,
   on the owner's decision, a statement in the control mount: an
   acknowledgement the sender rejects ([§FS-replica.10](requirements.md#10-erasure-at-home) item 4), or a statement
   that made a fault, before the owner signs a resume ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6).
   A live epoch's control record is replaced only in the window
   [§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 3 names, by a corrected record for the same epoch,
   the refused one set aside outside `epochs/`, where home never reads it.
   A status read before the replacement may already be stale, and a
   replacement made after the sender accepted refuses the live epoch until
   the record it accepted is put back ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 2).
2. The signer is an external, authenticated publisher of replica
   checkpoints: one witness file of `histor.witness.v1` lines
   ([§FS-witness.1](requirements.md#1-payload)) per epoch, with durable manifests. It is not histor's
   publication path ([§FS-witness.3](requirements.md#3-publishing)).
3. Histor's part is verify.
   `histor --scope S --store V verify --witness-file F --require-witness`,
   with S's scope file carrying the `[replica]` table, checks the epoch's
   control and its chain from local bytes and passes only on an
   authenticated `equal` ([§FS-witness.4](requirements.md#4-verifying)). A receiver receipt is no evidence
   of outside custody.

### 13. Limits and suspension

1. A session ends after 120 s without progress, and at 3 h. The vault lock
   is waited for 60 s. Each (machine, organization) has one session at a
   time: receive takes `session_lock` without waiting, and a held lock is
   `lock_failed`, a session refusal sent before any frame is read. The site
   creates that file, owned by root and writable by root alone, so no
   receiving uid can remove or replace it, even in a sticky directory every
   uid may write, such as `/run/lock`. Receive opens it
   `O_NOFOLLOW|O_NONBLOCK` and requires, by `fstat`, a regular file with one
   link, owned by root and writable by its owner alone; as for the
   enrollment ([§FS-replica.2](requirements.md#2-enrollment) item 2), only a `failpoints` test build also
   accepts a file of mode 0444 that the running uid owns, for the isolated
   proof. A missing file, or one it refuses, is `lock_failed` too, and
   receive never creates it. Progress is a byte read from or written to the
   peer. At either limit home reads and writes no further byte of the peer,
   lets a commit or repair already under way finish with its ledger line and
   creates no buffer after it, then removes the session's buffers, writes a
   `refused` line with `transport_failed` to the sessions ledger, and exits
   1 with that code, sending no further frame; neither that line nor the
   error output holds the exit for more than 5 s. A release build has no clock override: only a
   `failpoints` test build scales these timers or seeds the ledger's clock.
2. Every size is checked before it is written, so no file-size limit trips: a
   record, object or unit over its limit is `unit_too_large`, a session or
   day budget `budget_exceeded`.
3. A full quota or device, ENOSPC or EDQUOT, is `disk_full`: the unit is
   refused and cleaned, other scopes continue, and nothing is deleted to make
   room.
4. Every count is bounded: 256 scopes in a hello, 1024 acknowledgements, 4096
   ids in a need page or a repair list, 256 suspension entries.
5. `<control>/suspend/` holds one empty file per suspension, named by a full
   scope id, or the one file named literally `organization`. Receive reads
   the names only, once per session: a named scope, or every scope of the
   entry when `organization` is present, is refused `home_suspended`, and
   nothing held is deleted. A directory of more than 256 entries, or one
   that exists and cannot be read, suspends every scope, and an entry named
   otherwise is passed over. The host writes and removes the entries.
6. The sender suspends what it can observe. `origin_rewritten` and
   `replica_home_regressed` stick to their scope until an accepted epoch
   ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 4). A scope holds one: `origin_rewritten` found on a scope
   that holds `replica_home_regressed` takes its place, and the scope stays
   sticky, since the same epoch clears either and the stored receipt stays
   the regression's evidence; a regression found on a rewritten scope
   changes nothing. An acknowledgement whose signature its verifier
   rejects ([§FS-replica.10](requirements.md#10-erasure-at-home) item 6), a control record whose signature its
   verifier rejects or that fails its bindings ([§FS-replica.11](requirements.md#11-recovery-epochs-and-control-records) item 3), or a
   request from home that [§FS-replica.9](requirements.md#9-the-sender) item 5 forbids, held, erased, carried
   or out-of-unit bytes among them, sticks to the organization: the sender
   appends a canonical fault entry to `faults.json` ([§FS-replica.9](requirements.md#9-the-sender) item 6),
   whose SHA-256 is its fault id. A verifier that never ran
   ([§FS-replica.2](requirements.md#2-enrollment) item 4) makes no fault. Every fault is recorded, one found
   while the organization is sticky too: each entry names the one before it
   as its `prior`, and the last entry's id is the organization's `fault`. A
   fault whose `cause`, `scope` and `epoch` equal an entry's already there
   adds none, so a statement relayed again in every session adds no entry.
   The run that finds a fault appends its entry before it ends; one it
   cannot append ends the scope it was found on `io_failed`, that scope's
   own code stored first, so the run says the fault went unrecorded.
   Only a `histor.resume.v1` record, `{schema, organization, fault}`, signed
   under `histor-control`, relayed by home from
   `<control>/resume/<organization>.json`, `<organization>` being the
   enrollment entry's, and verified with `control_verifier` ([§FS-replica.2](requirements.md#2-enrollment)
   item 4), clears the organization, and only when it names this
   organization and its last fault id. Since each entry names the one before
   it, the owner's signature then covers every fault recorded, and a resume
   that names an earlier one changes nothing. The sender reads a resume only
   while the organization is sticky and only from the session's first state
   frame, where one in a later frame is outside the protocol; it writes the
   record and its signature as `verify/statement.json` and its `.sig`
   ([§FS-replica.9](requirements.md#9-the-sender) item 6), runs the verifier on them, and then requires the
   exact shape, canonical JSON, this organization and the last fault id. A
   resume that fails any of these, its signature included, changes nothing
   and is no fault. One that passes removes `faults.json` in one durable
   transition, for the runs after it: the session it arrives in stays as its
   hello declared. The resume never clears a
   scope's code. It removes nothing that made a fault: the owner has the host
   remove or replace the statement that failed before signing the resume
   ([§FS-replica.12](requirements.md#12-outside-evidence) item 1), or the session the resume arrives in faults
   again as it judges that statement after the resume: a new first entry,
   its `prior` null, whose id the resume does not name.

   A sticky scope is one with its own code, or any scope while the
   organization is sticky. The sender still sends its hello, whose entry for
   a sticky scope carries `sticky {code, fault}` ([§FS-replica.4](requirements.md#4-protocol) item 2); it
   offers no unit for a sticky scope and answers its repair pages with `gone`
   alone, judging each id still ([§FS-replica.8](requirements.md#8-repair) item 2). A fault's code is
   `epoch_control_invalid` for cause `control` and `replica_refused` for
   `request` or `ack`, and the organization's code is its last fault's. A
   scope's own code goes in `code` even while the organization is sticky,
   and when the run finds a fault on that scope, with the organization's
   `fault` beside it, and the scope ends `rewritten` or `regressed` with it. Any other scope on which the run found a fault
   ends `refused` with that fault's code, and `protocol_violation` as its
   `detail` for a request; a scope held only by the organization ends
   `refused` with the organization's code and a null `detail`
   ([§FS-replica.9](requirements.md#9-the-sender) item 7). No flag clears a sticky code, `--hold 0` included,
   and nothing is destroyed.

### 14. Refusals and error codes

1. The replica's codes, all exit 1:

   | Code | Meaning |
   |---|---|
   | `replica_behind` | home's head is past the sender's offer: home holds records the origin lacks or the hold has not released |
   | `replica_diverged` | home's chain forks from the origin's |
   | `replica_home_regressed` | home answers below the stored receipt |
   | `replica_refused` | home's code is unknown, home broke the protocol, or the verifier rejected the signature of an acknowledgement home relayed |
   | `origin_rewritten` | an observed head left the origin's chain; detail `truncated` for a shorter chain |
   | `transport_failed` | the transport failed, stalled or hit the deadline |
   | `protocol_unsupported` | an unknown protocol, record schema or kind, `observe` included |
   | `protocol_violation` | an out-of-sequence, unknown or over-cap frame |
   | `policy_unpinned` | the record names a policy not pinned at enrollment |
   | `budget_exceeded` | a session or day budget |
   | `unit_too_large` | an object, record or unit over an enrolled or negotiated limit, with a typed `limit` |
   | `epoch_control_invalid` | a missing or invalid epoch control, or a live one other than the record the sender accepted |
   | `epoch_unaccepted` | the hello's epoch is not the live epoch |
   | `record_rejected` | the record id is in the rejected suffix |
   | `home_suspended` | home has suspended admission |
   | `origin_file_refused` | the sender's open refused a file, with its `case`, or the sender cannot read the origin's chain, with a null detail |

2. It reuses `usage`, `scope_forbidden`, `scope_unknown`, `identity_conflict`,
   `bytes_missing`, `disk_full`, `lock_failed`, `io_failed` and
   `selector_invalid`, and in refused frames the verify findings
   `record_noncanonical`, `record_invalid`, `record_hash_mismatch`,
   `sequence_invalid`, `scope_mismatch`, `object_mismatch` and `erased`
   ([§FS-verify.3](requirements.md#3-findings)). An acknowledgement that fails a binding, or whose verifier
   never ran, is a count, not an error; one whose signature its verifier
   rejects makes the organization sticky ([§FS-replica.13](requirements.md#13-limits-and-suspension) item 6).
3. A replica outcome exits 0 or 1. Exit 2 is only for a usage error, a
   `--scope` that names no configuration row among them (`scope_unknown`,
   [§FS-cli.3](requirements.md#3-which-scopes-a-call-may-see) item 5), and for erase-confirm's `selector_invalid`; any other
   reused code that [§FS-cli.4](requirements.md#4-exit-codes) gives exit 2 exits 1 here.
4. A refused frame and a result carry codes and typed details only: neither
   side echoes the other's bytes into its output, its stderr or its ledger.
5. A refusal removes exactly its own unit's buffers, staged files and the
   object files it created, and a refused first commit what it made of the
   epoch's vault ([§FS-replica.6](requirements.md#6-admission) item 7); nothing is quarantined, and it leaves
   one bounded `refused` ledger line ([§FS-replica.7](requirements.md#7-ledger) item 2). After a crash, and
   never after a refusal, a replica may hold only:
   1. staged files in the vault's `tmp/`, reclaimed under the next lock
      ([§FS-append.2](requirements.md#2-crashes) item 1);
   2. object files of a unit whose records were not all published:
      unreferenced held bytes ([§FS-erase.1](requirements.md#1-arguments) item 1), reused by the retry;
   3. record files `HEAD` does not reach, orphans that confer nothing;
   4. an epoch's vault, or part of one, with no `HEAD` or with its genesis
      alone, as a first commit or its removal leaves it: the next unit's
      commit completes it or builds on it;
   5. session directories under `incoming` whose lock is free, reclaimed by
      the next receive;
   6. a missing ledger line, or an `.acked` behind the acknowledgements
      echoed, for a unit whose `HEAD` moved: the side files follow `HEAD`;
   7. at the sender, a temporary file beside a state file whose rename did
      not happen, ignored and replaced by the next write.

## FS-privacy: the record is private to whoever runs histor

### 1. No daemon before confinement

Until confinement, the origin "server" is the `histor` CLI, one vault per
scope under `~/.local/share/histor/<scope>/` outside every checkout, and a
timer. Subject to [§FS-privacy.3](requirements.md#3-what-histor-never-takes), an enrolled home may additionally run
`histor replica receive` as a bounded CLI invocation started by sshd for one
authenticated connection and ended with it. No histor process listens on a
socket or remains after the connection or bounded timer invocation that
started it. That bounded lifetime is not what makes the copy safe; the
conditions of [§FS-privacy.3](requirements.md#3-what-histor-never-takes) are. This permits custody reception, not a
general remote read service. The host watch and signer that [§FS-privacy.3](requirements.md#3-what-histor-never-takes)
requires are site programs, not histor's, and the daily audit runs histor's
own `verify` on the host; the signer's key and retained monotonic state are
protected from the watch and the audit. Each runs to completion when systemd
starts it, and none listens on a socket or stays resident. The twelve
existing verbs keep their contracts; `replica` is the thirteenth ([§FS-cli.1](requirements.md#1-the-verbs)),
and its protocol is specified in its own section ([§FS-replica](requirements.md#fs-replica-custody-copies-at-an-enrolled-home)).

### 2. Ownership and isolation

1. Ownership comes only from explicit declarations: an ephor matter,
   private-source rules, akoe account ownership, owner-enrolled collection
   rules, and, for a rhei-launched session, where its plan lives. A working
   directory never assigns an owner.
2. Each scope is its own vault, with no cross-scope deduplication, lookup or
   hardlinks.
   A home's frozen recovery epochs of one scope are that scope's own vaults
   ([§FS-model.1](requirements.md#1-four-ideas) item 1); they join no other scope and add no reader.
3. Sessions outside enrolled scopes are never copied, not even into a
   quarantine; they are reported only as counts per configured locator.

### 3. What histor never takes

Histor never collects credentials, keyrings, secrets files, environment values
or whole configuration homes. A secrets file is known by its whole name:
`.env`, `.env.*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, and names ending
in `credentials` or `credentials.json`; a source file such as
`credentials.rs` is not one. The rule holds whatever path leads to the file:
a session transcript whose name, as named or as its symlinks resolve, is a
secrets file is not taken either ([§FS-sources.3](requirements.md#3-sessions-in-phase-1)). Permitted originals are kept unredacted. A
redacted view is a labeled derived object that never claims the original's
hash.

Before confinement, one enrolled home custody location per scope is permitted
only while all five conditions below hold. Frozen recovery epochs and
protected snapshots are retained evidence at that location, subject to the
replica-epoch rules, and confer no additional reader authority.

1. **Protected sending authority.** One sender user per organization holds its
   sending keys, executable, configuration, timer and state outside agents'
   authority. Agents cannot read or use its keys through files, reachable agent
   sockets, executable substitution or configuration substitution. All
   predecessor sending keys are revoked.
2. **Checked admission.** Each enrolled machine and organization has its own
   receiving identity and tree. The receiver's specified and tested admission
   path accepts only bounded, hash-checked fast-forward extensions of the
   pinned full scope id, with canonical records, kind-specific policy rules,
   complete required object dependencies except bytes withheld by effective
   chain erasures or authenticated cumulative epoch-carried erasures.
   Append-only describes this admission path; it does not make the receiving
   uid unable to rewrite its files.
3. **Evidence outside the guest.** Before reporting independently verified
   home custody, a checker outside the guest validates the admitted state on an
   identified snapshot and obtains an authenticated checkpoint from a signer
   whose key no agent, sending or receiving identity, or guest can read, use or
   alter, and whose retained state none of them can alter. Recovery snapshots
   are inaccessible to the guest. The default retention is 48 hours of hourly
   points and at least 30 days of daily points, with the actual retention class
   recorded, subject to explicit owner erasure decisions. At least the last
   independently verified recovery point remains until a verified successor or
   an explicit owner decision supersedes it. Checks run at least hourly, report
   unauthorized changes they observe, and raise a stale-check alarm within two
   hours of the last successful check. Loss before the first protected
   checkpoint and changes undone between observations remain residual risks;
   not every transient or hourly state is retained for 30 days. A receiver
   receipt alone certifies none of this outside protection.
4. **The owner's acts stay the owner's.** Enrollment, retirement, deletion and
   recovery-epoch selection require authenticated host control records outside
   the guest, with authenticated execution evidence for completed destructive
   acts. Sending and receiving authority cannot authorize them. The person acts
   from a console or client no agent controls.
5. **No agent read or administrative route.** Nothing available on an
   agent-controlled machine returns home-copy bytes or grants home
   administration. The reach test covers keys and other credentials, reachable
   agent sockets, management interfaces, inherited or cached elevation and
   authenticated-session reuse, as well as the receiving command. Owner reads
   use a console or client no agent controls. Touch or PIN on an
   agent-controlled client does not satisfy this condition.

Each condition has a recorded synthetic acceptance check before cutover and an
effective deployment reach check where required. A discovered failure or an
overdue required check suspends affected new sends and admission and alerts the
owner; it destroys no retained copy. The sender enforces the failures it can
observe, the home enforces its findings and stale-check state, and the owner
records and suspends a failure discovered by the owner's reach check. An
unobserved failure cannot automatically stop a sender; that detection limit is
recorded rather than treated as permission.

A deployment record names unmet conditions and their closures. The present
rsync archive is non-conforming. It may be preserved and hardened, but this
exception does not authorize new rsync sends. Continued interim sending
requires an explicit, dated owner variance naming the unmet conditions,
residual exposures and an expiry or cutover end condition. Recording a failure
does not waive it. Agent and worker home reads, cross-scope agent queries,
encrypted per-scope replication, sealing, real mail and the general scoped
service still wait for confinement and their own approved designs.
[§DF-home-copy](docs/decisions/functional/home-copy.md#df-home-copy-one-checked-custody-copy-at-home-before-confinement)

### 4. Public output

1. The public carriers, the trailer and the PR block, are opaque. Model and
   cost publication is off by default.
2. No scope id, root id, matter name or path appears in public output.

### 5. Not confinement

Same-user routing is not confinement. Until confinement, agents share the
owner's uid and can read and forge accessible origin history. A conforming home
copy ([§FS-privacy.3](requirements.md#3-what-histor-never-takes)) adds independently retained custody and grants agents no
home read authority; it authenticates neither authorship nor the
organizational provenance of the content. It preserves what the origin
supplied, including forgeries and foreign or employer content carried in
enrolled originals. Erased bytes are withheld from ordinary histor reads and
may remain physically retained pending owner review, snapshot expiry and the
observed expiry of any enrolled backup copies. The owner, the home's checks and
administrators can read mounted plaintext. The home adds a second plaintext
site, parsers and retention exposure. Owner reads or acts from an
agent-controlled client expose their contents or authority to that agent and
do not satisfy the pre-confinement home conditions. [§DF-home-copy](docs/decisions/functional/home-copy.md#df-home-copy-one-checked-custody-copy-at-home-before-confinement)

### 6. Erasure and witness

Erasure is container-aware ([§FS-erase](requirements.md#fs-erase-container-aware-erasure-with-a-tombstone)), and witness payloads carry no content
([§FS-witness.1](requirements.md#1-payload)).

### 7. This repository

No transcript, prompt or fixture taken from a real session is ever committed
to this repository; its tests use synthetic data only. [§GRUND-histor.2](docs/grund.md#2-what-histor-does-about-it)

## FS-acceptance: phase 1 and its offline proof

### 1. Phase 1 delivers

1. the twelve verbs;
2. the vault format;
3. rhei roots and native archives;
4. accounting-named sessions;
5. git revisions with thin and self-contained bundles;
6. forge pull-request observations from `--from-json`, or `gh` when online;
7. work binding and hooks;
8. disposal custody;
9. trace, restore, verify and erase.

The opt-in calls that bind, keep and dispose from a fleet's scripts live with
those scripts, outside this repository.

### 2. Phase 1 does not deliver

Praktor-decoded interactive capture, ephor archive intake, akoe, the socket
service and off-machine replicas. Off-machine replicas arrive with [§RM-home](docs/roadmap.md#rm-home-one-checked-custody-copy-at-home-before-phase-2),
under [§FS-privacy.3](requirements.md#3-what-histor-never-takes), with their own proof, [§FS-acceptance.7](requirements.md#7-the-replicas-proof).

### 3. The offline proof

`tests/phase1` runs with `--manifest fixtures/phase1/manifest.json`. The
manifest pins full digests of every fixture pack, expected response, policy
and observation, script fixture, checkpoint and synthetic adapter output; of
the driver and the histor build; of rhei v0.7.0 (exactly
`a4f5f872a410c407bbfb2afff2f54e60098e5e3f`); of Git 2.43.0 semantics; and of
the zstd reader. A placeholder digest fails.

### 4. Isolation

1. The proof needs isolated homes, a fixed TZ and locale, a controlled Git
   configuration and hidden originals.
2. The runner tries `unshare`, then a configured `bwrap` or `podman` wrapper,
   and otherwise fails with `harness prerequisite failed: isolation unavailable`.
   There is no non-strict acceptance mode. [§DF-isolated-proof](docs/decisions/functional/isolated-proof.md#df-isolated-proof-the-acceptance-proof-runs-isolated-or-not-at-all)
3. An internal test clock and RNG, with deterministic scheduling, produce
   frozen goldens. There is no production clock override.
   [§DF-phase1-goldens](docs/decisions/functional/phase1-goldens.md#df-phase1-goldens-the-first-proof-freezes-normalized-transcripts-over-hand-written-packs)
4. Unit and integration tests run anywhere.

### 5. Fixture packs

1. Every committed pack is synthetic ([§FS-privacy.7](requirements.md#7-this-repository)).
2. **The legacy pack** has the shape of a pull request made before histor
   existed: a landing, an issue, one rhei root with two runs, invocations
   across two harnesses, recorded micro-USD kept apart from the pull request's
   rounded summary, a review of a pre-rebase head, and a patch-id pairing with
   the landed commit as a candidate. Its gaps are the native manifest, the
   prompts, the trailer and the recorded rewrite. An owner may run the same
   checks on a private export of a real legacy pull request through a private
   manifest; that export is never committed, and public logs never claim its
   hashes.
3. **The native pack** is a pre-generated, isolated, pinned rhei v0.7.0
   stub-agent run with strict inputs.
4. A fresh-producer check compares each new run only to its own captures.

### 6. Checks

| Check | Assertion |
|---|---|
| Ingest and idempotency | Keeping twice adds no record or object and returns the same receipt. A new review adds metadata only; changed bytes add a version. |
| Legacy answers | With originals hidden, line, commit, pull-request and issue queries reproduce the legacy pack's answer: exit 0 ordinarily and 3 strict; absent work 0 and 4; a missing file at `HEAD` without `--rev` is 2. |
| Native custody and recovery | Prune fixture originals, restore with prerequisites, and compare tar hashes, every prompt and config, inventories and native findings. Diff A against C. A missing base refuses, except with `--allow-partial`. |
| Answer equality | Raw trace bytes are equal across reindex, relocation, HOME, TZ and locale changes, alias rename and policy edits, for complete, partial and erased stores. Encoding fixtures include DEL and the tie rules. |
| Binding, launches, hooks | Second-tree and same-tree work, joins, a cleared launch, a reused tree, raw residue, two detached starts reusing W, and no false terminal receipt. The child's exit takes precedence. Multi-ref and deletion pre-push for SHA-1 and SHA-256. A covered backport has W1 and W2 once each; a covered revert and rebase carry W, and a plain cherry-pick, revert, rebase or am carries none. |
| Rewrites | Review-start custody; a completion target that drifted; missing A, B or OLD stops before the rebase; missing C stops the push; OLD equal to B; failure of the atomic successor. |
| Topologies | Self-contained and custodian-dependent bundles, a missing base, a zero-distance receipt, the orphan fallback, all merge bases with ties, plus stack, retarget, release-only, queue, squash with and without forge, multi-work squash, merge parents and abandoned work. |
| Disposal | The retirement gap plus worktree custody; two roots plus an uncommitted output; unowned refusal; a changed boundary; a full disk; durable loss; continuous writer exclusion. Nothing automatically deletes the archive. |
| Crash, integrity, index | Fault-inject every fsync and rename boundary: before `HEAD`, no receipt; after `HEAD`, a retry recovers it. Corrupt objects, records, parents and `HEAD` fail. Index states as [§FS-verify.3](requirements.md#3-findings). |
| Erasure, witness, scope | Intent withholds; a pending erasure fails; a completed erasure verifies with the trace partial; no resurrection. Witness states, off publication, and failed publication after custody. Source combinations, selectors, prefix collisions, raw show, empty log, ownership conflicts and hidden scopes. |
| Archive digest | A tar whose hash differs from its manifest digest: `--digest MANIFEST` passes, `--digest TARHASH` fails `native_verify_failed`. |

### 7. The replica's proof

The replica has an offline proof of its own, beside phase 1's, whose runner,
fixtures and goldens it leaves untouched. [§DF-isolated-proof](docs/decisions/functional/isolated-proof.md#df-isolated-proof-the-acceptance-proof-runs-isolated-or-not-at-all)

1. A pipe pair joins two histor processes, a sender and a receiver, inside
   the isolation of [§FS-acceptance.4](requirements.md#4-isolation). It needs no loopback and opens no
   socket.
2. A compile-time `failpoints` feature stops a test build between the named
   steps of an admission, a send, an erasure and a restore's publication, and
   scales its timers. It exists only in test builds: a check of the release
   artifact proves it absent.
3. External kills at random points join a crash at every named step. After
   each, verify of the scope with its `[replica]` table finds only
   informational findings, except that it finds `head_missing` alone in an
   epoch's vault a crash left with no `HEAD` ([§FS-replica.14](requirements.md#14-refusals-and-error-codes) item 5), and
   answers `scope_unknown` where the crash left no `VAULT_FORMAT` either.
   `HEAD` is the old head or the last record of a unit of the session
   ([§FS-replica.5](requirements.md#5-commit-units) item 1), a retry admits, orphans are only of the kinds of
   [§FS-replica.14](requirements.md#14-refusals-and-error-codes) item 5, those it says the next lock, receive or write reclaims
   are gone once the retry has taken that lock, run that receive or made that
   write, and the sender's state parses with no false sticky code.
4. Every case runs on a synthetic scope:
   - fast-forward, noop, behind, diverged at an equal `seq`, and diverged by a
     longer fork;
   - a lost receipt adopted at or below the offer, and home heads on the
     origin's chain but past the offer and past the origin's head, each
     refused `replica_behind`, not `replica_diverged`, with no receipt moved
     and no held object served;
   - a null offer against a home whose epoch vault holds only genesis,
     answered `noop` and refused by neither side;
   - a forged object; an oversize record, object and unit, against enrolled
     limits below the sender's too; an unenrolled scope;
   - an unpinned policy, a null-policy capture, a declare with a policy, and
     a bad `erase-complete` link;
   - `gone` without an erasure, and `gone` covered by an extended unit;
   - an unknown kind in one scope's `kinds` while another scope proceeds,
     and an unknown kind before any need;
   - a stalled peer, the deadline, a concurrent session and the 60 s lock
     wait;
   - a cross-scope object;
   - carried cases 1 and 2, a third epoch, the rejected suffix, an unaccepted
     epoch, a missing or invalid control, and a control whose carried set
     lacks a suspect-suffix target;
   - repair of a corrupt and of a missing object, in a scope with no new
     records too, and the refusal of an erased repair;
   - a repair id that a pending erasure past the receipt withholds answered
     `gone`, and repair pages offered to a sticky sender and for a scope the
     sender judged regressed, each answered `gone` with no object byte;
   - a carried id in a repair page for a scope the sender judged behind or
     diverged, or holds sticky for `origin_rewritten`, which ends the session
     and makes the organization sticky, and an id outside such a scope's
     receipted range that is neither held, erased nor carried, answered
     `gone` with no fault;
   - `disk_full` by EDQUOT;
   - a FIFO and a symlink at a buffer, and a buffer changed before its
     re-stage;
   - a refused receive umask, and, in a default build, the refusal of a
     self-owned enrollment, of a self-owned control file and of
     `allow_same_device = true`;
   - acknowledgements relayed until echoed, more than 1024 of them echoed
     over later hellos, an acknowledgement of a frozen epoch, forged
     acknowledgements, an acknowledgement that fails only a binding, relayed
     in every session until the host removes it and shown in status, and an
     acknowledgement and a control record whose verifier never ran, neither
     of which makes a fault;
   - a resume that clears only an organization fault, and a second fault
     found while the organization is sticky, recorded and shown in status,
     which a resume naming the first leaves sticky;
   - erase-confirm run twice, and its refusal of an origin vault;
   - scope ids that share an 8-hex prefix; budgets; ledger bounds, a refused
     unit's `refused` line, and the monthly ledger file;
   - a zstd bomb;
   - the sender's open of a FIFO, a symlink, a hardlink and a swapped
     directory;
   - the hold, `--hold 0` from a terminal only, observations recorded before a
     failed transport, the three fork cases, and `--offline`;
   - peer text never surfacing, and protocol skew;
   - every failpoint, and external kills at random points;
   - the admission bound measured at limits the test chooses, with wall time
     and peak memory recorded.
5. "Proved offline" covers protocol and storage only. The host's containment,
   its forced command, accounts, mounts, limits, watch and signer, is proved
   by the deployment's reach test, outside this repository.
6. `tests/replica` runs, isolated, as `cargo test --features replica-proof
   --test replica -- --manifest fixtures/replica/manifest.json`; the
   `replica-proof` feature sets `failpoints` and compiles each replica
   integration test as a plain function the runner calls. Its manifest
   names each case of item 4, in that item's own words, with the tests that
   prove it, every failpoint with the crash that reaches it, the count and
   seed of the random kills, and the limits the bound is measured at unless
   `--max-record-bytes`, `--max-object-bytes` and `--session-bytes` choose
   others. Inside the isolation it runs the replica's integration tests, a
   crash at every failpoint a pipe pair reaches and the random kills, each
   followed by item 3's checks, and the measured bound, whose wall time and peak resident
   memory it reports, as item 7's run reports them; a histor's peak it
   cannot read fails the bound. It refuses, exit 1 with
   `harness prerequisite failed: git is not on PATH`, before anything runs
   where no `git` answers on the isolation's `PATH`, since a replica
   integration test, which runs anywhere ([§FS-acceptance.4](requirements.md#4-isolation) item 4), returns early
   without one and would count as passed. A kill that stops no live process is drawn again. The
   two points no pipe pair reaches are crashed by the integration tests the
   manifest names, each followed by what item 3 asks that applies there: a
   restore's publication leaves nothing published and no file but its
   staging directory, which the next restore reclaims as it publishes
   ([§FS-restore.3](requirements.md#3-publication)); the sender's acceptance of an epoch leaves the old
   epoch in force, its state parsing with its own sticky code, no file at
   the sender but its state files and the temporary file
   [§FS-replica.14](requirements.md#14-refusals-and-error-codes) item 5 allows, and the control accepted when it is relayed
   again. A case of item 4 the manifest does not name, or one it names that
   item 4 does not, a failpoint the build declares that the manifest does
   not name, a case with no proof, a proof the runner does not hold, or a
   replica integration test it does not run fails the run before anything
   runs. The runner is a `failpoints` build, so the refusals item 4 names
   for a default build are proved by that build's own tests, which the
   manifest names.
7. The same runner measures the bound alone and unisolated, where a home's
   container allows no namespace, so the bound is measured inside the home's
   own limits ([§FS-replica.2](requirements.md#2-enrollment) item 6). It runs as `replica-<hash>
   --unisolated-bound --max-record-bytes R --max-object-bytes O
   --session-bytes S [--histor FILE] [--seed N] [--work DIR]`, R, O and S
   required, no manifest read and no other section run. It makes a scratch
   directory, mode 0700, a fresh name under the temporary directory or the
   `--work` that must not exist, and removes it when it ends, pass or fail.
   The synthetic origin, home and sender, their verifier scripts, the `HOME`, XDG and temporary
   directories every process it starts is given, and the pause file all lie
   in it, so it writes nothing outside it; it opens no socket and enters no
   namespace. Before it makes anything it refuses, exit 1 with a message, to
   run as root or with any effective capability, under a umask the receive
   refuses ([§FS-replica.1](requirements.md#1-roles-and-forms) item 2), with no `git`, without any of `/bin/sh`,
   `/bin/cat`, `/usr/bin/sha256sum` and `/usr/bin/cut`, which its verifier
   scripts run by those paths, or with a histor, the one built beside it or
   the one `--histor` names, that it cannot read or that carries no
   `admit.after_head` failpoint, where its pause waits. It prints
   one `histor.replica.report.v1` document on stdout, the report the
   isolated run writes, with `isolated` false: `passed`, `failed`, and
   `bound`, which holds `max_record_bytes`, `max_object_bytes`,
   `session_bytes`, `record` `{files, record_bytes, measured}`, `object`
   `{object_bytes, measured}` and `unit` `{records, record_bytes,
   measured}`, each `measured` being `{wall_ms, receive_peak_kib,
   send_peak_kib}`; anything else it says goes to stderr. `record` is a
   unit whose one record nears R and `object` one whose object nears O,
   each sent by histor's sender under a session that holds it. `unit` is
   one unit of captures, each within R, whose records with the objects
   they name reach S, at a home enrolled at R, O and S; histor's sender
   sends minimal units ([§FS-replica.5](requirements.md#5-commit-units) item 1), so a scripted peer sends it
   and its `send_peak_kib` is null. Isolation is not needed there because this run proves nothing: it judges no answer a
   hidden original, the network or the host's configuration could make pass
   ([§FS-acceptance.4](requirements.md#4-isolation) item 1), every path it reads or writes is its own, and
   what it yields is a measurement the owner reads before enrolling. Every
   claim of items 3 and 4 stays with the isolated run, which still measures
   the bound too. The owner builds it from the reviewed commit with `cargo
   test --locked --release --no-run --features replica-proof --test replica
   --target-dir target/replica-proof`, whose `Executable tests/replica/main.rs
   (target/replica-proof/release/deps/replica-<hash>)` line names it, and
   copies it with the `failpoints` histor built beside it,
   `target/replica-proof/release/histor`, which `--histor` then names. That
   histor is never installed, the check of the release artifact (item 2)
   refuses it, and its own target directory keeps it from replacing a
   release build's.
