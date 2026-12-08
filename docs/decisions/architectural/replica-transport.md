# DA-replica-transport: an SSH forced command per connection, plaintext objects, and checks outside the guest

**Decision (agora histor-server, V-A32, V-A09, V-A12, V-A06, V-A14, V-A07,
V-A31, V-A33, V-D08, V-A28).** How the replica's bytes move, and what of its
safety histor's own code carries. [§FS-replica](../../../requirements.md#fs-replica-custody-copies-at-an-enrolled-home) [§FS-privacy.3](../../../requirements.md#3-what-histor-never-takes)

## 1. One invocation per connection

The transport is SSH with a forced command: sshd authenticates one connection
and starts `histor replica receive` for it, and the invocation ends with the
connection. Histor adds no daemon, no listening port and no crate, and holds
no SSH key or knowledge: `send --via` runs the program it is given, and
`receive` speaks on its stdin and stdout.

## 2. Plaintext objects, compressed by SSH

Objects cross as plaintext, with SSH's compression on. Home compresses bytes
an agent chose but never decompresses a bitstream an agent built, which is
where decoder bugs bite. Two parsers at home still see agent-chosen input with
no exploit in front of them, and both are residuals, quoted in section 7: the
encoder that writes the vault (row 16) and the host watch's JSON parse
(row 15). The sender is not spared either: as the protected identity, it
decodes, through its bounded decoder, each object an agent could have written
in the origin vault, before the hash check, so a decoder bug there is row 11's
exploited sender ([§FS-replica.9](../../../requirements.md#9-the-sender) item 2). Strict bounds apply to every size, count and
time.

## 3. Identities

Home has one receiving identity, account, key and tree per (machine,
organization), so a broken receiver reaches one tree. The origin has one
protected sender per organization, holding only that organization's key,
hold, receipts and observations; a key at the owner's uid, even a hardware
one, stays usable by anything running as the owner.

## 4. Evidence on the host

Integrity evidence is made outside the guest. A site watch checks an
identified snapshot in full and then asks a root oneshot signer, started with
no socket, to sign a checkpoint under one refusal list; the daily audit runs
histor's own `verify`. The signer is additional site software, not histor's.
"Proved offline" covers the protocol and storage; the host's containment is
proved only by the deployment's reach test.

## 5. The C library

`libc` supplies open flags and errno values; histor makes no new `unsafe`
call for the replica ([§AR-crate.1](../../architecture/crate.md#1-dependencies) item 6).

Not a residual. The sender's open race is a defect that blocks cutover until the open discipline closes it. In that race, a symlink, FIFO, hardlink or swapped directory makes the sender read a file the agent cannot read. The discipline is: `O_NOFOLLOW|O_NONBLOCK`, then `fstat` shows a regular file the vault owner's uid owns, then a capped, hashed read. It is proved by a synthetic FIFO, symlink, hardlink and directory-swap acceptance test. What remains is in rows 2 and 5: a swap to a file the agent can already read, and a content change between the open and the hash.

## 6. Staging

`.incoming` holds plaintext buffers on its own per-organization dataset,
outside the vault's, never snapshotted, under its own quota and mounted
separately. Admission re-stages each buffer through the one append path into
the vault's own `tmp/` under the lock, because a rename between mounts fails.
Row 13 names the window this leaves: a snapshot taken during admission, of
the staging `V/tmp/` of the vault V or of objects published for a unit whose
`HEAD` has not moved, can keep that unit's bytes after the unit is refused.

## 7. The residuals that bear on histor's code

The site's deployment record keeps the complete list: 22 rows, 11 mechanisms
the first design credited with more than they do, and 4 hazards it did not
name. That record is in a private repository histor's readers cannot open, so
the rows and the omission that bear on histor's own code are quoted here in
full, with the edits both participants sign marked. CT, in row 16, is the
container that is the home's guest, where the receiver runs.

| # | Capability or hazard, status and control | Concrete example |
|---|---|---|
| 2 | **Direct residual, hidden by policy-pin wording:** it forges canonical records under an approved policy and puts foreign or employer bytes into enrolled originals. Pins authenticate neither authorship nor provenance. | Org-a's approved transcript object contains synthetic employer text. |
| 3 | **Direct residual, hidden by set-aside:** a forged intent permanently withholds its targets from ordinary histor reads. Review prevents recognized destructive authorization; decline does not undo withholding. Owner forensic export stays separate. | A forged intent for X blocks normal X reads after decline. |
| 4 | **Direct custody-loss residual, missing:** it forks or deletes origin history before sending. Observed-head ancestry checks catch observed forks, including equal-seq and longer forks, but not unseen between-poll states. A 24-hour hold is not a maximum loss interval; offline time can extend it. | A appears and disappears between hourly polls; no protected observer saw A. |
| 5 | **Direct residual, partly named:** it stops capture or sends by replacing owner capture code/units, removing ACLs, changing scope lists, forcing an unpinned policy, dropping the tunnel, withholding sources or forging plausible keep/noop status. Independently enrolled per-scope alarms detect some stalls, never completeness. **[edit]** Changing an opened regular file's content can cause hash refusal and remains direct denial of service. The protected-file disclosure/FIFO defect is a gate to close before cutover by implementing `O_NOFOLLOW\|O_NONBLOCK`, checking the opened descriptor for regular type and the configured vault-owner uid before reading, and passing synthetic FIFO, symlink, hardlink and intermediate-directory-swap acceptance checks. This establishes neither path containment nor provenance. | Hourly noops continue while one session is never captured. **[edit]** Alternatively, an agent changes an object mid-read and the receiver refuses its hash. |
| 11 | **One additional compromise, named:** an exploited sender gets its organization's key, ACL reads and protected receipt/observation/ack state, and bypasses its hold. Per-organization users contain that one compromise; a present cross-organization agent can still attempt to exploit every sender separately. Already sent plaintext cannot be recalled. | Org-a's sender exploit clears org-a's observation, not personal's. |
| 13 | **Receiver compromise, partly named:** its uid rewrites/deletes its live tree, invents ledger/need/repair/unsigned-ack reports and encodes data into replies, ids or timing. Signed completion verification rejects invented acks. No protected custody is promised before a checked snapshot; changes between observations may be lost or missed. **[edit]** A snapshot taken during a session can retain that session's refused bytes if its buffers are snapshotted. Unsnapshotted `.incoming` closes that transport-buffer gap; a snapshot of `V/tmp/` or uncommitted publications during admission can still retain later-refused bytes. Live cleanup does not delete snapshots. | The receiver deletes X before the next snapshot; yesterday's protected checkpoint survives, today's X may not. **[edit]** A snapshot taken while X is in `V/tmp/` retains it after the unit is refused. |
| 15 | **Host-reader compromise, partly named:** a watch can obtain false future attestations within its signing authority; an audit can report false green. Origin-chosen JSON reaches the watch without a preceding receiver exploit. Pure-Python scanning, bounds and separate authority reduce exposure, not the possibility of compromise. | A malicious canonical record reaches the independent watch parser directly. |
| 16 | **Direct parser exposure, missing:** the home's C zstd encoder receives agent-influenced plaintext without an earlier receiver exploit. This is a potential memory-corruption/logic surface as well as a resource surface. Honest-encoder output is not proven incapable of triggering a later decoder bug. | A chosen plaintext exercises an encoder edge case before any CT compromise. |
| 18 | **Recovery/retention hazard, missing:** a restore or later epoch can lose carried erasures, decisions or revocations; pruning can lose the last recovery point. Carry the cumulative target set, restore data/control together, replay revocations/decisions, and never silently prune protected recovery holds. **[edit]** An authorized epoch image/handoff includes authenticated control and verifier trust; an enrolled replica refuses a chain-only downgrade. | E3 must still withhold X erased in E1 even when E2 never named X. |
| 21 | **Evidence limitation, missing:** a signature authenticates the checker's statement, not true origin history, authorship or complete capture. Sender receipts add regression evidence, not proof against a home that lies about retaining bytes. | A host signed H yesterday and deletes X today while continuing to report H. |

Row 18 also carries the other participant's sentence, which the verdict keeps beside the edit above: If `.incoming` shares a snapshotted dataset, a snapshot taken mid-session keeps a refused session's plaintext for the retention horizon. `.incoming` on its own unsnapshotted dataset closes this.

The first of the four omissions bears on the sender's observations ([§FS-replica.9](../../../requirements.md#9-the-sender)
item 4): the first-observation fork **[edit]**: an already substituted origin
can present internally consistent history before a protected observer sees any
head.

## 8. The proof

The offline proof is a pipe pair between two histor processes inside the
acceptance isolation, with a compile-time `failpoints` feature that a check
of the release artifact proves absent, and external kills beside it. It needs
no loopback ([§FS-acceptance.7](../../../requirements.md#7-the-replicas-proof)).
