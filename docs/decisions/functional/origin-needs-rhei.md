# DF-origin-needs-rhei: a scope holds a rhei root only when it enrolls rhei

**Decision (E2E r3).** An origin is a rhei source. `init --plan-root` refuses,
exit 2 `usage`, unless `--sources` enrolls rhei (`rhei` or `both`), and a
scope file that declares an origin (an `[origins.<name>]` table or a name in
`[enrollment] origins`) without `[sources] rhei = true` refuses, exit 2, as an
invalid value does.
[§FS-init.1](../../../requirements.md#1-what-it-creates) [§FS-scope-file.3](../../../requirements.md#3-keys)

**Why.** `init --sources agents --plan-root P` wrote `rhei = false` and an
origin, and `keep --all` still held every root under it and reported their
runs, tasks, sessions and models, while the session locators `init` writes
only for rhei were missing, so the agent logs those roots name stayed unheld.
`rhei = false` had no effect. The alternatives were to skip origins in
`keep --all` (leaving a declaration that silently does nothing, and a
single-target keep or `begin --rhei` that still holds the root) or to write
locators for agents-only scopes (which keeps rhei capture in a scope that says
it has none). Refusing the combination where the scope file is read is one
rule at one place: every command reads the file through it, roots resolve only
under declared origins, and the locator rule of [§FS-scope-file.2](../../../requirements.md#2-generic-defaults) stays true for
every scope that can hold a root.
