# histor

> **Experimental.** Nothing here is stable: a version on crates.io promises
> nothing to the next, and a pinned build runs on the owner's machines. [§GRUND-histor.4](docs/grund.md#4-experimental)

The witness of how each change was made. For any pull request, histor answers
with the agent sessions that wrote it, the [Rhei](https://github.com/agent-grounds/rhei)
plans that drove them, and the exact prompts those sessions were given.
[§GRUND-histor](docs/grund.md#grund-histor-a-finished-change-can-say-how-it-was-made)

A pull request shows what changed and nothing about how. The sessions, the
runs and the rendered prompts all exist for a while, on some machine, and are
gone or have moved on by the time someone asks. Histor is the server that
memorizes them and ties them to the change they produced. [§GRUND-histor.1](docs/grund.md#1-the-making-is-lost)
[§GRUND-histor.2](docs/grund.md#2-what-histor-does-about-it)

## Status

The design is decided, and phase 1 is built: the twelve verbs, and the offline
acceptance proof that CI runs isolated on every change. The behavior is specified
first, in [`requirements.md`](requirements.md): the model and its
identifiers, the thirteen verbs with their options, outputs and exit codes, the
vault format, custody of revisions and workspaces, trace, restore, verify and
erasure, privacy, and the offline acceptance proof [§FS-acceptance](requirements.md#fs-acceptance-phase-1-and-its-offline-proof). The crate's
layout is in [`docs/architecture`](docs/architecture) [§AR-crate](docs/architecture/crate.md#ar-crate-one-binary-crate-laid-out-so-each-build-task-owns-its-files), the rulings
behind the behavior in [`docs/decisions/functional`](docs/decisions/functional),
and the order of the work in [`docs/roadmap.md`](docs/roadmap.md):
[§RM-phase-1](docs/roadmap.md#rm-phase-1-the-smallest-record-that-answers-how-a-pull-request-was-made), then [§RM-phase-2](docs/roadmap.md#rm-phase-2-after-phase-1-in-this-order), which waits until phase 1's record has
been useful to a person. [§RM-home](docs/roadmap.md#rm-home-one-checked-custody-copy-at-home-before-phase-2) adds the `replica` verb before phase 2, as
a custody exception rather than earned scope. Versions are published on
crates.io (`cargo install histor`), and a build pinned by digest runs on the
owner's machines: `cargo build`
builds the one binary from source, and `histor --help` lists what each verb
does.

What histor memorizes is private to whoever runs it. This repository holds the
server, never the record. [§GRUND-histor.2](docs/grund.md#2-what-histor-does-about-it)

## The name

ἵστωρ, *histor*: in Homer, the one a dispute is taken to, because they know
what happened. The word for inquiry, *historia*, comes from it.

## License

[MIT](LICENSE)
