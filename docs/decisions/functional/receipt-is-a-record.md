# DF-receipt-is-a-record: a receipt is a typed record id

**Decision (D03).** A receipt is `record:<64hex>`, the id of the record that
confers custody, or `null`. `histor.result.v1` is
`{schema, operation, status, record, receipt, items, omitted, findings}`
([§DF-receipt-lists-omissions](receipt-lists-omissions.md#df-receipt-lists-omissions-a-receipt-lists-what-it-left-out)), and there is no second receipt shape. [§FS-model.3](../../../requirements.md#3-receipts) [§FS-output.3](../../../requirements.md#3-historresultv1)

**Why.** One shape, like a commit id. A receipt is then something a person can
`histor show`, verify by hashing its file, and compare across retries: a retry
after a lost response returns the same id. [§FS-append.2](../../../requirements.md#2-crashes)
