# AR-replica: the replica's two sides, built on the store's one append path

`src/replica/` holds the home's receiver and the origin's sender of
[§FS-replica](../../requirements.md#fs-replica-custody-copies-at-an-enrolled-home). It writes inside a vault only through `src/store/`: the receiver
admits through `chain::admit` and repairs through `repair::repair_objects`
([§AR-store](store.md#ar-store-the-vault-its-chain-and-its-one-byte-form) item 4), `erase-confirm` deletes through
`confirm::delete_targets`, and
the sender never writes in a vault. Why the transport
is an SSH forced command with plaintext objects is [§DA-replica-transport](../decisions/architectural/replica-transport.md#da-replica-transport-an-ssh-forced-command-per-connection-plaintext-objects-and-checks-outside-the-guest).

## 1. Modules

| File | Holds | Realizes |
|---|---|---|
| `src/cli/replica.rs`, `src/cli/replica_receive.rs` | The `clap` subcommands `receive`, `send`, `status` and `erase-confirm`; and receive's start-up checks, its session and its watchdog's cut. | [§FS-replica.1](../../requirements.md#1-roles-and-forms) |
| `mod.rs` | The module root. | [§FS-replica](../../requirements.md#fs-replica-custody-copies-at-an-enrolled-home) |
| `frame.rs` | The frame codec: length, type, per-type caps checked before the payload. | [§FS-replica.4](../../requirements.md#4-protocol) |
| `proto.rs` | Every other payload type, decoded strictly. | [§FS-replica.4](../../requirements.md#4-protocol) |
| `hello.rs` | The hello, its protocol judged before its other fields. | [§FS-replica.4](../../requirements.md#4-protocol) |
| `state_frame.rs` | The state frame and the relayed statements it carries. | [§FS-replica.4](../../requirements.md#4-protocol) |
| `enroll.rs` | `histor.home.v1` and the enrollment file guard. | [§FS-replica.2](../../requirements.md#2-enrollment) |
| `layout.rs` | A full scope id and epoch to their paths. | [§FS-replica.3](../../requirements.md#3-layout-and-staging) |
| `epoch.rs` | The epoch control record: parse, verify, bindings, and at home a new epoch's carried set held to the previous control and every earlier epoch vault. | [§FS-replica.11](../../requirements.md#11-recovery-epochs-and-control-records) |
| `guard.rs` | The file guard for the enrollment, the control directory and the session lock, and the process's ids, capabilities and umask from `/proc/self/status`. | [§FS-replica.2](../../requirements.md#2-enrollment) [§FS-replica.3](../../requirements.md#3-layout-and-staging) [§FS-replica.13](../../requirements.md#13-limits-and-suspension) |
| `receive.rs` | The receiver's session: start-up checks, the session lock, the frame loop. | [§FS-replica.1](../../requirements.md#1-roles-and-forms) [§FS-replica.4](../../requirements.md#4-protocol) |
| `verdict.rs` | Each offered scope's state frame: enrollment, kinds, control, epoch, the record the hello names, then the verdict from the vault read-only. | [§FS-replica.4](../../requirements.md#4-protocol) |
| `admit_session.rs`, `unit.rs`, `commit.rs`, `need.rs`, `stage.rs` | Per-record checks, need pages and their answers, a unit's commit and the vault its first commit makes, repair pages, `.incoming` buffers. | [§FS-replica.6](../../requirements.md#6-admission) [§FS-replica.8](../../requirements.md#8-repair) |
| `ledger.rs` | The monthly ledger files. | [§FS-replica.7](../../requirements.md#7-ledger) |
| `limits.rs` | Budgets, the no-progress watchdog and the deadline. | [§FS-replica.13](../../requirements.md#13-limits-and-suspension) |
| `control.rs` | The control directory's suspension entries and repair list. | [§FS-replica.8](../../requirements.md#8-repair) [§FS-replica.13](../../requirements.md#13-limits-and-suspension) |
| `config.rs`, `state.rs`, `output.rs` | The sender's configuration, its durable state directory, and its results. | [§FS-replica.9](../../requirements.md#9-the-sender) |
| `origin.rs`, `cut.rs` | Safe origin reads, the cut and its chain, and the units cut from it. | [§FS-replica.5](../../requirements.md#5-commit-units) [§FS-replica.9](../../requirements.md#9-the-sender) |
| `transport.rs`, `send.rs`, `judge.rs` | The child or stdio transport, its writer thread and watchdog, the session, and the judgement of each state frame. | [§FS-replica.1](../../requirements.md#1-roles-and-forms) [§FS-replica.9](../../requirements.md#9-the-sender) |
| `exchange.rs`, `serve.rs`, `repair.rs` | A unit's pre-pass, records, need pages and receipt; each object sized, streamed and checked before its last frame; and the answers to repair pages. | [§FS-replica.5](../../requirements.md#5-commit-units) [§FS-replica.8](../../requirements.md#8-repair) |
| `late.rs` | Home's refusal of a scope the sender left before home's empty page, kept when it is read late and applied to that scope. | [§FS-replica.4](../../requirements.md#4-protocol) |
| `hold.rs`, `scope.rs`, `status.rs`, `erasures.rs`, `resume.rs` | Observations and the hold, one scope as a send carries it and the codes that stick to it, `replica status` and the erasures it shows, `histor.resume.v1` and the organization's fault entries. | [§FS-replica.9](../../requirements.md#9-the-sender) [§FS-replica.13](../../requirements.md#13-limits-and-suspension) |
| `acks.rs`, `ack_verify.rs`, `faults.rs` | The relay at home of acknowledgements and the resume record, and the `.acked` files; an acknowledgement's verification at the sender, the intents its receipts cover and the hello's echo; the organization's fault a forged one makes. | [§FS-replica.10](../../requirements.md#10-erasure-at-home) [§FS-replica.13](../../requirements.md#13-limits-and-suspension) |
| `accept.rs` | The sender's acceptance of a relayed control: verified, bound to its state and chain, and adopted in one durable transition, with the evidence kept, the carried set the sender never sends and the record its hello names. | [§FS-replica.11](../../requirements.md#11-recovery-epochs-and-control-records) [§FS-replica.9](../../requirements.md#9-the-sender) |
| `confirm.rs` | `erase-confirm`: its enrollment, epoch and vault, the store's deletion and the ledger line. | [§FS-replica.10](../../requirements.md#10-erasure-at-home) |

Beside them: `src/store/admit.rs`, `kinds.rs`, `safe.rs`, `repair.rs` and
`withheld.rs` ([§AR-store](store.md#ar-store-the-vault-its-chain-and-its-one-byte-form)), `src/witness/verifier.rs`, the pinned-verifier
runner every signature check shares ([§AR-witness](witness.md#ar-witness-checkpoints-are-compared-locally-and-published-outward)), and the top-level
`src/failpoint.rs`.

## 2. Rules

1. Plaintext objects are never decompressed on receive: no file under
   `src/replica/` calls a zstd decoder, and no receive path decodes bytes from
   the wire, a buffer or the control directory. The one object the receiver
   reads back is a tree an earlier unit left held, which tree closure needs
   ([§FS-replica.6](../../requirements.md#6-admission) item 6): it goes through the store's bounded reader,
   from bytes home itself compressed, and closure reads every tree one entry
   at a time. The sender decodes origin objects through the store's bounded
   decoder.
2. The receiver's uid comes from the `Uid:` line of `/proc/self/status`, its
   effective capabilities from the `CapEff:` line, and its umask from the
   `Umask:` line; histor calls no `libc` function for any of them.
3. Every count, size and time is bounded where it is read: frame payloads
   before their first byte, need pages, scopes and acknowledgements per
   hello, ledger lines, the control directory's entries, objects and records
   against the negotiated limits, the no-progress watchdog, the session
   deadline and the bounded lock. The watchdog is a thread with atomics, not
   `poll(2)`: a read blocked on a silent peer cannot be woken without one,
   so it cuts the session by exiting the process. Once it decides to cut, no
   further byte of the peer moves; any commit or repair under way finishes
   with its ledger line, the session's buffers are removed, and the line and
   the error the cut writes hold the exit for at most 5 s.
4. Every directory and file the receiving side creates, in a vault and
   beside it, gets its mode explicitly, through `DirBuilderExt::mode` and
   `OpenOptionsExt::mode`, and is never `chmod`ed; receive and erase-confirm
   refuse a umask that would mask a bit of those modes
   ([§FS-replica.3](../../requirements.md#3-layout-and-staging) item 5). The sender's state directory, outside any vault,
   creates each directory and file with its mode and then sets it with a
   `chmod`, so it holds 0755 and 0644 whatever the sender's umask
   ([§FS-replica.9](../../requirements.md#9-the-sender) item 6).
5. The `failpoints` Cargo feature exists only in test builds. `failpoint!`
   compiles to nothing without it; with it, a point named in
   `HISTOR_FAILPOINT` aborts the process, injects ENOSPC or EDQUOT, or pauses
   it until a test lets it go on; the directives also scale the timers and
   seed the clock the ledger reads. A check of the release artifact fails on
   any failpoint marker.
6. No file under `src/replica/` writes a vault's `HEAD`, and no file under
   `src/store/`, `src/sources/` or `src/restore/` imports `replica`.
