# DF-home-copy: one checked custody copy at home, before confinement

**Decision (agora histor-server, V-A01, V-A02, V-A04).** Before confinement, a
scope may have one enrolled home custody location, and only while the five
conditions of [§FS-privacy.3](../../../requirements.md#3-what-histor-never-takes) hold. Home receives through
`histor replica receive`, one bounded invocation per authenticated connection
([§FS-privacy.1](../../../requirements.md#1-no-daemon-before-confinement)). [§FS-privacy.5](../../../requirements.md#5-not-confinement) says what the copy adds and what it costs, and
[§RM-home](../../roadmap.md#rm-home-one-checked-custody-copy-at-home-before-phase-2) is the milestone that builds it.

**Basis.** The owner's rulings 47 and 48, recorded in the hardware repository,
the owner's private repository that records the home's hardware and its
deployment:
histor's record is stored back at home, and every project the owner runs
through ephor is recorded, the employer's excepted. A session transcript
vanishes from its harness's store after 30 days, so a record kept only on the
machine it was captured on is lost with whatever an agent or a failed disk
takes from that machine. How the copy is made safe enough before confinement
is the verdict of the histor-server agora of 2026-12-08, with the rulings on
its disputes.

The usefulness gate of [§GRUND-histor.4](../../grund.md#4-experimental), that phase 1's record has been useful
to a person at least once, is not shown met. Keeping the record off the machine
it was captured on is therefore not earned scope. It is a custody exception the
owner ruled, and it adds custody, not answers: no question histor answers today
is answered differently, or answered at all for the first time, because a copy
sits at home.

**The five conditions, and why each exists.**

1. **Protected sending authority.** A sending key an agent can use lets that
   agent replace or delete what home holds, or clear the hold that keeps a
   same-day erasure from leaving. One protected sender user per organization
   keeps the keys, the hold and the record of what the sender observed and was
   receipted out of the agents' reach. It keeps agents off the transport and the
   hold. It does not bound what reaches home: an agent still writes the origin
   vault, and the sender faithfully sends what it finds there.
2. **Checked admission.** The receiver is the first code at home that parses
   bytes an agent chose. Admitting only bounded, hash-checked fast-forward
   extensions of a pinned full scope id, with each record kind's policy rule,
   means the home tree grows only the way histor's own append grows a vault,
   and a forged or mistyped scope never enters. Append-only is a property of
   that tested path, not of the kernel: the receiving uid can still rewrite its
   own files.
3. **Evidence outside the guest.** A compromised receiver can rewrite its tree
   and report anything. Only a check made outside it, on a snapshot it cannot
   reach, and signed by a key that no agent, sending or receiving identity, or
   guest can read, use or alter, and whose retained state none of them can
   alter, says what home holds. The retained state is the signer's last signed
   head per epoch: whoever can reset it can have a rewound or forked head
   signed with the genuine key. A receiver receipt
   certifies none of this.
4. **The owner's acts stay the owner's.** Enrollment, retirement, deletion and
   the selection of a recovery epoch can destroy or redirect custody. If the
   sending or receiving authority could authorize them, so could the parties
   the copy is kept against.
5. **No agent read or administrative route.** Home holds plaintext of every
   enrolled scope in one place. Any route to it from an agent-controlled
   machine, a credential, a reachable socket, a cached elevation or a reused
   session, turns kept history into history an agent reads.

**The seven misses.** The text [§FS-privacy.5](../../../requirements.md#5-not-confinement) replaces said that histor "adds
persistence, not access". That argument misses:

1. provenance: a hash proves which bytes were kept, never who caused them;
2. new readers: the home's administrator, root in the guest, the host checkers, whoever holds a disk with the pool's encryption key or the unlocked host; a stolen encrypted disk alone discloses nothing;
3. new parsers: origin-chosen plaintext reaches the receiver's encoder, and origin-chosen record JSON reaches the host watch, both with no prior exploit; the audit parses what the receiver wrote;
4. erased bytes outlive their erasure at the origin, kept until the latest of owner review, snapshot expiry and observed expiry of any enrolled backup;
5. cross-organization and employer content inside an enrolled transcript;
6. agent-reachable owner authority: owner reads and acts from an agent-controlled client expose the copy or its administration to agents; so does any credential an agent can use on the home or its host;
7. "cannot rewrite" holds by tested admission code plus observed outside checkpoints, not by the kernel.

**The rsync archive.** The copy the owner keeps at home today, written by
rsync, meets none of the five conditions and is non-conforming. It may be
preserved and hardened, but this exception authorizes no new rsync send. A
dated owner variance for interim sending, with its residuals and its end, is
recorded in the deployment record, not here.

**Fixed ground amended in so many words.** The design changes three things
histor's earlier text held fixed:

1. the verb set: [§FS-cli.1](../../../requirements.md#1-the-verbs) gains `replica`, and [§FS-privacy.1](../../../requirements.md#1-no-daemon-before-confinement) no longer says
   that the command line contract stays the same at every later stage; every
   existing verb keeps its contract, and the new verb is an exception to
   [§DF-small-surface](small-surface.md#df-small-surface-the-smallest-option-set-plus-one);
2. [§FS-vault.1](../../../requirements.md#1-layout), for replicas only: where a replica vault lives, its
   group-readable modes, the mapping of a full scope id and an epoch to sibling
   vaults, and staging and control kept outside the v1 entries, whose layout
   does not change;
3. the per-scope "one" wording, for replicas only: [§FS-model.1](../../../requirements.md#1-four-ideas) item 1 and the
   scope noun of [§FS-model.2](../../../requirements.md#2-five-nouns) admit frozen recovery epochs beside one live
   epoch, and through the same exception so does the agora matter's own "one
   linear chain per scope".

**Not amended.** [§FS-records.3](../../../requirements.md#3-genesis-and-links) (one parent, `seq` plus one, the scope-derived
genesis, in every epoch); the isolation contract of [§FS-privacy.2](../../../requirements.md#2-ownership-and-isolation) item 2;
[§FS-objects.1](../../../requirements.md#1-objects), [§FS-vault.2](../../../requirements.md#2-readable-without-histor) and [§FS-canonical-json](../../../requirements.md#fs-canonical-json-one-byte-form-for-everything-histor-writes); [§FS-append.1](../../../requirements.md#1-order), [§FS-append.2](../../../requirements.md#2-crashes)
item 1 and [§DF-staging-reclaimed](staging-reclaimed.md#df-staging-reclaimed-the-locks-next-holder-reclaims-staging), which a foreign admission uses rather than
excepts; [§FS-erase.3](../../../requirements.md#3-rules) item 2, so nothing resurrects an erased hash; [§FS-witness.2](../../../requirements.md#2-modes-and-independence)
item 3, so no endpoint rewinds; and the owner's rulings 46, 47 and 48.

**What still waits.** The home copy is plaintext under the disk encryption of
the pool, the home host's storage pool that holds it: root on its host, and the unlocked pool, read every organization's
copy. Sealing per organization waits for confinement and its own design, and so
do agent and worker home reads and cross-scope agent queries ([§RM-phase-2.4](../../roadmap.md#4-after-confinement)).

**Rejected.** Claiming the usefulness gate met: nothing shows it. Deploying the
copy as hardware alone, with no milestone and no spec change: histor's own text
would then forbid what runs at home.
