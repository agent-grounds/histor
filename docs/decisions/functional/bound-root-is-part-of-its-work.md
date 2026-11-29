# DF-bound-root-is-part-of-its-work: a root bound by begin is part of its work

**Decision (D16).** `begin --rhei ROOT` records, in its `bind` record, the
relation `ROOT part-of W` with basis `declared`, where W is the work the root
is bound to. A later keep of the root, with or without `--work`, then reaches
W through that relation, and trace of W lists the root.
[§FS-begin.1](../../../requirements.md#1-the-binding-environment)

**Why.** The bind record already named the root in its details, but details
join nothing ([§FS-trace.9](../../../requirements.md#9-what-the-walk-reads)): only a relation, a `work` array or a tree entry
reaches a record. A driver that kept the root without `--work`, trusting the
binding to name it, got a root whose trace was `no_record` and a work whose
trace held no root. Requiring every driver to repeat `--work` would make the
binding a second, unchecked source of the same fact. The relation is the
fact `begin` already asserts when it reuses W for the root, so recording it
adds no surface and follows the existing `part-of` assertion `keep --work`
makes ([§FS-keep.3](../../../requirements.md#3-roles-and-options) item 5).
