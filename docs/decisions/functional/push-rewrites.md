# DF-push-rewrites: a push relates a replaced head to the pushing work by rewrites

**Decision (D13).** The pre-push hook keeps every replaced or deleted remote
head with role `superseded`. When a work W is bound, the record names W and
each kept head H is related as `W rewrites H` with basis `declared`; the hook
never asserts `H part-of W`. Who produced H stays whatever earlier records
say. [§FS-hook.2](../../../requirements.md#2-pre-push)

**Why.** A push over a head says only that W replaced it. The head may have
been produced under another work, whose trailer and records already say so;
a `part-of` assertion would claim it for W and make trace name W as its only
work. `rewrites` is the relation type that already says what the push did, so
the surface does not grow. A direct `keep --as superseded --work W` keeps its
`part-of` ([§FS-keep.3](../../../requirements.md#3-roles-and-options)): its caller declares the association.
