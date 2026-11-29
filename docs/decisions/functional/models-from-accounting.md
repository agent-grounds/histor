# DF-models-from-accounting: a root's invocation records are its model rows

**Decision.** A keep of a rhei root writes one model row per distinct
(`state`, `model`, harness) of its invocation records under
`runtime/accounting/invocations/`, with role the `state` and source unit
`invocation`. `known_micro_usd` is the exact sum of `pricing.amount_micro`
over the records rhei priced in USD; every other record (`unpriced`,
`partial-price`, `not-applicable`, another currency, no `pricing`) counts in
`unknown_count`, so an unpriced row is `null`, never 0. Each row lists the
sessions its records name and cites its first record. Trace takes a root's
rows from the newest reached capture of that root only.
[§FS-sources.1](../../../requirements.md#1-what-each-source-can-establish)

**Why.** Rhei alone must establish accounting, and its invocation records
already carry the model, the state and the price, yet no adapter turned them
into rows, so every answer had an empty `models` collection while the same
records gave the run its tasks. Grouping by the sort key's own fields keeps
several models on one work as separate rows without averaging
([§FS-coverage.6](../../../requirements.md#6-models-and-cost)). A partial price is a lower bound, not the cost, so only a
full USD price is known; adding it to the count of unknowns keeps the exact
recorded figure apart from what is missing. Each capture holds the root's
whole accounting, so summing rows across captures would count the same
invocation twice; the newest capture answers, as with coverage. Rhei records
one `model` per invocation, and the row keeps it as written.
