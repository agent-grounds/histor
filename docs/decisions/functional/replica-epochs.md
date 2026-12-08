# DF-replica-epochs: recovery opens a new epoch, and erasures carry forward

**Decision (agora histor-server, V-A19, V-C11, V-C12, V-C13, V-C18, V-D05,
V-D09).** Recovery from a bad home history never rewinds a vault. The owner
signs an epoch control record that the protected sender verifies and accepts;
the old epoch's vault and witness are frozen, the new epoch is a new vault with
a new witness endpoint, and a cumulative carried set of erased targets passes
through every later epoch, restore and handoff. A record naming a carried target
is admitted without its bytes.
[§FS-replica.11](../../../requirements.md#11-recovery-epochs-and-control-records) [§FS-model.1](../../../requirements.md#1-four-ideas) [§FS-restore.6](../../../requirements.md#6-scope-images)

**Why not set the bad suffix aside.** The first design let the owner move a bad
tail of home records aside and move `HEAD` back. It fails three ways:

- histor decides what is erased from the chain `HEAD` reaches, so moving
  `HEAD` back past an erasure makes its target readable again, while the
  erasure's files sit on as orphans ([§FS-erase.3](../../../requirements.md#3-rules) item 2);
- a witness endpoint refuses a lower sequence or another head at the same
  one ([§FS-witness.2](../../../requirements.md#2-modes-and-independence) item 3), so a rewound chain could never be checkpointed
  again without amending that rule;
- when the bad records came from the origin vault itself, as an agent's forged
  record or forged erasure does, the sender still holds them: after the set
  aside it either reports that home went backwards or simply sends the same
  records again, and nothing refuses them, since their names are free once
  moved.

A new epoch keeps every endpoint linear: the frozen vault is evidence, and
the new one starts from genesis with its own checkpoint sequence.

**The carried set.** It is the union of every inherited carried set and every
effective erasure target accepted in any earlier epoch, the suspect home-only
suffix included, and every later epoch inherits it even when its chain never
names a target. Two synthetic cases decide its shape:

1. X is named at seq 5, a suspect intent at seq 10 erases it, and the
   corrected origin ends at 9. Epoch 2 admits 1-9 without X's bytes and reads
   through 9; a read of X answers "erased, per the epoch's control record".
2. X appears only in a suspect 10-11, and the corrected origin ends at 9. It
   neither holds, references nor registers X, so it can never erase X itself
   ([§FS-erase.1](../../../requirements.md#1-arguments) item 1). Epoch 2 admits and reads through 9, and X stays
   carried into epoch 3 although epoch 2 never names it.

**Rejected alternatives.**

- **The whole-epoch gate,** under which a new epoch stayed unreadable until
  the origin erased every carried target. In case 2 the epoch could never
  open, because an origin cannot erase what it never held. Withdrawn by its
  author in the agora's third round.
- **The source-erasure stall,** under which a unit stopped at the first record
  naming a carried target until the origin erased it: case 1 would read only
  through seq 4. Asking the origin for a new erasure adds no safety once the
  same authenticated control governs every replica reader and restore; it only
  forces an origin act because home's history was forged. Withdrawn in the
  fourth round.

**Where the qualification goes.** A home keeping frozen epochs of a scope
beside its live one changes how many vaults a scope has, not the isolation
contract. So the scope model ([§FS-model.1](../../../requirements.md#1-four-ideas) item 1) and the scope noun
([§FS-model.2](../../../requirements.md#2-five-nouns)) take the qualification, and [§FS-privacy.2](../../../requirements.md#2-ownership-and-isolation) item 2, "no
cross-scope deduplication, lookup or hardlinks", only gains a cross-reference:
several epoch vaults of one scope join no other scope and add no reader.

**Restore and handoff.** Both texts the agora wrote stand together, since they
do not contradict each other. The image of a replica epoch carries its control
as a sibling artifact beside the unchanged v1 vault, with verifier trust
pinned outside the untrusted package, and an enrolled replica refuses a
downgrade to the chain alone; after a restore the owner erases natively any
carried target the restored chain references, and the rest stay as withheld
hashes that `keep`, `reindex` and import refuse. A bare chain prefix is not a
self-sufficient authorized recovery: without the control, a later reader
could not know which targets an earlier epoch erased.
