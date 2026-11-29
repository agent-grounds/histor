# DF-noop-receipt: a repeat reports the receipt the first call reported

**Decision (D62).** A `noop` result names the record it matched in `record`
and derives `receipt` from it by the same rule an appending call uses: the
record, when there is at least one item and every item is `held` or
`held_dependent`, and `null` otherwise. A result without items confers no
custody, so init's receipt is `null` on creation and on an identical repeat,
and a repeated erasure and a reindex report `null` as well.
[§FS-output.3](../../../requirements.md#3-historresultv1)
[§FS-init.2](../../../requirements.md#2-repeats-and-conflicts)

**Why.** A receipt is the id of a record that confers custody
([§FS-model.3](../../../requirements.md#3-receipts)), and a retry after a lost
response must return the same id it would have returned the first time
([§DF-receipt-is-a-record](receipt-is-a-record.md#df-receipt-is-a-record-a-receipt-is-a-typed-record-id)).
A genesis, an erasure record or the `HEAD` a reindex matched holds no target
bytes; naming it as a receipt on the second call alone made the same question
answer in two shapes.

**Alternatives.** Naming the matched record as the receipt on every noop kept
the old wording of item 2, but then the receipt depended on whether the call
was a repeat, not on what is held. A special case for init alone was rejected:
the rule is one line shared by every verb.
