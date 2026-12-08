# Architectural decisions

Decisions about how the system is built, and the tradeoffs behind them. One file per decision; each H1 declares a `DA-<slug>` ID and the body is the record.

Cite a decision from the architecture point it settles, so the structure and the argument for it stay one hop apart. A decision that nothing cites is a note, and `grund check` will say so.

By convention every decision under this directory is linked from this index, and `grund check` verifies it: each ID appears here once, as a full Markdown link that `grund fmt --write` writes and keeps current. Grouping, ordering, and the prose around the link set are yours.

| ID | Subject |
|---|---|
| [§DA-replica-transport](replica-transport.md#da-replica-transport-an-ssh-forced-command-per-connection-plaintext-objects-and-checks-outside-the-guest) | Decision (agora histor-server, V-A32, V-A09, V-A12, V-A06, V-A14, V-A07, V-A31, V-A33, V-D08, V-A28): an SSH forced command per connection, plaintext objects, and checks outside the guest |

This index is navigational — citations should target the decision ID directly, never this file.
