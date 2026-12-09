# AR-trace: the walk, and the projections of its answer

`src/trace/` reads authoritative records and objects only, and computes one
answer that three renderers print. [§FS-trace](../../requirements.md#fs-trace-walk-back-from-anything-to-how-it-was-made)

1. The walk collects nodes and relations from the chain prefix of the cut,
   under the effective erasures. [§FS-trace.1](../../requirements.md#1-the-walk) [§FS-trace.3](../../requirements.md#3-a-cut)
2. Coverage and gaps are evaluated against the historical policy each
   observation retained, never the current scope file. [§FS-coverage](../../requirements.md#fs-coverage-graded-answers-and-named-gaps) [§FS-trace.8](../../requirements.md#8-projection-stability)
3. The answer is projected to `histor.trace.v1` with every collection sorted
   by its key and the tie rule; the text and PR renderings read that same
   projection. [§FS-trace.4](../../requirements.md#4-text) [§FS-trace.5](../../requirements.md#5-json) [§FS-trace.7](../../requirements.md#7-the-pr-block)
4. Model rows are joined to the models each held session says served it
   (`served.rs`): a row names the served model and keeps the requested one,
   and a further model gets a `transcript` row of its own. [§FS-sources.8](../../requirements.md#8-served-models)
5. Each work of an answer is graded on its own parts (`parts.rs`): what is
   `part-of` it through no other work, so a sibling work's rows never stand
   in for a work's missing root or session. [§FS-trace.9](../../requirements.md#9-what-the-walk-reads) A work no
   record retaining a policy names (`Record::records`, the rule `link`,
   `begin --work` and a block line share; any keep under the work writes
   such a record) is a gap, never skipped.
   [§FS-link](../../requirements.md#fs-link-declare-a-missing-association) item 2
6. Before the walk, a pull request's observed joins and commits are read from
   its newest observation alone, and a block line nothing else ties to the
   pull request is set aside as a `claim_unrecognized` gap (`claims.rs`); a
   newest observation that could not list the commits keeps the last listing
   standing and is a `commits_undetermined` gap.
   [§FS-revisions.8](../../requirements.md#8-links-in-commits-and-pull-requests)
   The walk follows a pull request's commit relation and its block's joins
   from the pull request only (`claims::only_from_pr`), so a commit never
   enters a pull request that carries it, nor a work one whose block names
   it.
   [§FS-trace.9](../../requirements.md#9-what-the-walk-reads) item 1
