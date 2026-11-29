# DF-staging-reclaimed: the lock's next holder reclaims staging

**Decision (D74).** Every writer stages in `tmp/` only while it holds the
scope lock. The next append, once it holds the lock and before it stages,
removes whatever `tmp/` holds, and reindex does the same. There is no verb for
it, no age threshold and no grace period. A record file `HEAD` does not reach
is not staging and stays. [§FS-append.2](../../../requirements.md#2-crashes) [§FS-reindex](../../../requirements.md#fs-reindex-rebuild-what-is-derived)

**Why.** A writer killed mid-keep leaves its staged bytes behind, and a large
file makes that costly; left alone it would survive every later keep. The
lock is the one proof that no writer still holds them, so its next holder can
remove them with no timestamp and no window in which live staging could go.
Git needs `gc`'s grace period because it has no such lock; histor has one, so
it needs neither the period nor the extra verb. The witness checkpoint, which
also stages, takes the lock for the same reason.
