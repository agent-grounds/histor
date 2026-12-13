# Functional decisions

Product-behavior decisions and the tradeoffs behind them — *why* the behavior is the one it is. One file per decision; each H1 declares a `DF-<slug>` ID and the body is the record.

Cite a decision from the spec point it settles, so the rule and the argument for it stay one hop apart. A decision that nothing cites is a note, and `grund check` will say so.

By convention every decision under this directory is linked from this index, and `grund check` verifies it: each ID appears here once, as a full Markdown link that `grund fmt --write` writes and keeps current. Grouping, ordering, and the prose around the link set are yours.

| ID | Subject |
|---|---|
| [§DF-explicit-binding](explicit-binding.md#df-explicit-binding-a-work-is-bound-explicitly-at-each-covered-launch) | R1: explicit binding at each covered launch |
| [§DF-review-start-custody](review-start-custody.md#df-review-start-custody-reviewed-code-is-held-from-the-start-of-its-review) | R2: reviewed code held from review start; atomic successor |
| [§DF-thin-bundles](thin-bundles.md#df-thin-bundles-bundles-are-self-contained-unless-a-custodian-retains-the-base) | R3: self-contained bundles unless a custodian retains the base |
| [§DF-retirement-in-phase-2](retirement-in-phase-2.md#df-retirement-in-phase-2-retirement-archive-intake-waits-for-phase-2) | R4: retirement archive intake waits for phase 2 |
| [§DF-receipt-is-a-record](receipt-is-a-record.md#df-receipt-is-a-record-a-receipt-is-a-typed-record-id) | D03: a receipt is a typed record id |
| [§DF-one-scope-vocabulary](one-scope-vocabulary.md#df-one-scope-vocabulary-one-scope-file-with-no-one-value-settings) | D03: one scope file, no one-value settings |
| [§DF-small-surface](small-surface.md#df-small-surface-the-smallest-option-set-plus-one) | D04: the smallest option set, plus `--supersedes` |
| [§DF-git-layout](git-layout.md#df-git-layout-storage-follows-gits-layout-and-keeps-erasable-data-in-bodies) | D05: git's storage layout; erasable data in bodies |
| [§DF-local-verify](local-verify.md#df-local-verify-verify-is-local-and-a-changed-store-always-reports) | D06: local verify; a changed store always reports |
| [§DF-hash-named-restore](hash-named-restore.md#df-hash-named-restore-restored-files-are-named-by-their-own-hashes) | D07: hash-named restore files, no-replace publish |
| [§DF-no-backfill](no-backfill.md#df-no-backfill-old-work-is-captured-like-new-work) | D08: no backfill mode; the manifest digest |
| [§DF-readable-trace-text](readable-trace-text.md#df-readable-trace-text-trace-text-prints-one-readable-line-per-row) | D79: trace text prints one readable line per row |
| [§DF-artifact-paths](artifact-paths.md#df-artifact-paths-an-artifact-row-names-its-path-held-or-not) | an artifact row names its path, held or not; show refuses a workspace |
| [§DF-text-string-lists](text-string-lists.md#df-text-string-lists-trace-text-prints-a-list-of-names-not-its-count) | D43/D79: trace text prints a list of names, not its count |
| [§DF-capture-identity](capture-identity.md#df-capture-identity-a-capture-is-recognized-by-a-time-free-identity) | T3: a capture is recognized by a time-free identity |
| [§DF-a-repeat-is-of-the-newest-observation](a-repeat-is-of-the-newest-observation.md#df-a-repeat-is-of-the-newest-observation-a-keep-repeats-only-the-newest-observation-of-each-of-its-targets) | a keep repeats only the newest observation of each of its targets |
| [§DF-root-identity](root-identity.md#df-root-identity-a-rhei-root-is-its-directory-not-its-path) | T3: a rhei root is its directory, not its path |
| [§DF-root-found-once](root-found-once.md#df-root-found-once-a-root-several-plan-root-patterns-find-is-kept-once) | A root several plan-root patterns find is kept once |
| [§DF-isolated-proof](isolated-proof.md#df-isolated-proof-the-acceptance-proof-runs-isolated-or-not-at-all) | D09: the acceptance proof runs isolated |
| [§DF-git-decides-authored](git-decides-authored.md#df-git-decides-authored-git-decides-what-a-disposal-holds) | E2E-7: git decides what a disposal holds |
| [§DF-dispose-covers-workspace](dispose-covers-workspace.md#df-dispose-covers-workspace-a-held-disposal-covers-the-workspace-source) | E2E r2: a held disposal covers the workspace source |
| [§DF-dispose-holds-head](dispose-holds-head.md#df-dispose-holds-head-a-disposal-holds-the-commits-only-head-or-a-local-branch-keeps) | E2E-9/D9: a disposal holds what only HEAD or a local branch keeps |
| [§DF-dispose-holds-own-repository](dispose-holds-own-repository.md#df-dispose-holds-own-repository-disposing-a-main-checkout-holds-what-only-its-git-directory-keeps) | E2E r2: disposing a main checkout holds what only its git directory keeps |
| [§DF-dispose-lists-after-reading](dispose-lists-after-reading.md#df-dispose-lists-after-reading-a-disposal-lists-its-boundary-after-its-last-read) | E2E r2: a disposal lists its boundary after its last read |
| [§DF-dispose-names-unheld-head](dispose-names-unheld-head.md#df-dispose-names-unheld-head-a-disposal-names-a-head-it-does-not-hold) | E2E r3: a disposal names a head it does not hold |
| [§DF-dispose-observes-refs](dispose-observes-refs.md#df-dispose-observes-refs-a-disposal-records-the-refs-each-held-tip-was-read-under) | E2E r2: a disposal records the refs each held tip was read under |
| [§DF-dispose-records-deletions](dispose-records-deletions.md#df-dispose-records-deletions-a-disposal-records-the-tracked-files-the-worktree-deleted) | E2E-31/D31: a disposal records the tracked files the worktree deleted |
| [§DF-dispose-records-prefix](dispose-records-prefix.md#df-dispose-records-prefix-a-disposal-records-where-its-boundary-sits-in-head) | E2E r3: a disposal records where its boundary sits in head |
| [§DF-dispose-refuses-mixed-ownership](dispose-refuses-mixed-ownership.md#df-dispose-refuses-mixed-ownership-a-disposal-refuses-what-another-scope-enrolls) | E2E r2: a disposal refuses what another scope enrolls |
| [§DF-dispose-omits-special-files](dispose-omits-special-files.md#df-dispose-omits-special-files-a-disposal-omits-every-special-file-in-its-boundary) | E2E r2: a disposal omits every special file in its boundary |
| [§DF-dispose-reads-flagged-files](dispose-reads-flagged-files.md#df-dispose-reads-flagged-files-a-disposal-reads-the-files-git-is-told-not-to) | E2E r3: a disposal reads the files git is told not to |
| [§DF-dispose-refuses-nested-repositories](dispose-refuses-nested-repositories.md#df-dispose-refuses-nested-repositories-a-disposal-refuses-a-nested-repository) | A disposal refuses a nested repository |
| [§DF-dispose-takes-a-directory](dispose-takes-a-directory.md#df-dispose-takes-a-directory-a-disposal-refuses-a-path-that-is-not-a-directory) | E2E r2: a disposal refuses a path that is not a directory |
| [§DF-dispose-takes-work](dispose-takes-work.md#df-dispose-takes-work-a-disposal-names-its-work-by---work-never-by-its-path) | E2E r1: a disposal names its work by `--work`, never by its path |
| [§DF-refusal-leaves-no-objects](refusal-leaves-no-objects.md#df-refusal-leaves-no-objects-a-call-that-appends-no-record-leaves-no-object) | E2E-32: a call that appends no record leaves no object |
| [§DF-receipt-lists-omissions](receipt-lists-omissions.md#df-receipt-lists-omissions-a-receipt-lists-what-it-left-out) | E2E-27: a receipt lists what it left out |
| [§DF-phase1-goldens](phase1-goldens.md#df-phase1-goldens-the-first-proof-freezes-normalized-transcripts-over-hand-written-packs) | T5: normalized goldens over hand-written packs |
| [§DF-one-commit-per-review](one-commit-per-review.md#df-one-commit-per-review-a-review-id-names-one-commit) | D42: a review id names one commit |
| [§DF-archive-verification-identity](archive-verification-identity.md#df-archive-verification-identity-an-archives-verification-state-is-part-of-its-identity) | D68: an archive's verification state is part of its identity |
| [§DF-erasure-audit](erasure-audit.md#df-erasure-audit-an-objects-log-shows-its-erasure) | D72: an object's log shows its erasure |
| [§DF-push-rewrites](push-rewrites.md#df-push-rewrites-a-push-relates-a-replaced-head-to-the-pushing-work-by-rewrites) | D13: a push relates a replaced head to the pushing work by `rewrites` |
| [§DF-rewriter-is-not-a-producer](rewriter-is-not-a-producer.md#df-rewriter-is-not-a-producer-a-work-that-rewrote-an-entity-is-not-its-work) | E2E r3: a work that rewrote an entity is not its work |
| [§DF-push-fast-forward](push-fast-forward.md#df-push-fast-forward-a-fast-forward-push-keeps-nothing) | D50: a fast-forward push keeps nothing |
| [§DF-push-any-object](push-any-object.md#df-push-any-object-a-pushed-head-is-kept-whatever-object-it-is) | E2E r3: a pushed head is kept whatever object it is |
| [§DF-push-reads-ref-bytes](push-reads-ref-bytes.md#df-push-reads-ref-bytes-the-pre-push-hook-reads-its-tuples-as-gits-bytes) | hunt: the pre-push hook reads its tuples as git's bytes |
| [§DF-shallow-history-is-missing](shallow-history-is-missing.md#df-shallow-history-is-missing-a-shallow-clone-lacks-the-history-below-its-cut) | hunt: a shallow clone lacks the history below its cut |
| [§DF-push-unreadable-scope](push-unreadable-scope.md#df-push-unreadable-scope-a-push-that-would-lose-a-head-stops-while-a-scope-that-may-enroll-it-cannot-be-read) | hunt: a push that would lose a head stops while a scope that may enroll it cannot be read |
| [§DF-empty-message](empty-message.md#df-empty-message-an-empty-commit-message-stays-empty-under-a-binding) | D21: an empty commit message stays empty under a binding |
| [§DF-hook-comment-string](hook-comment-string.md#df-hook-comment-string-the-commit-msg-hook-reads-comments-with-the-comment-string-of-the-git-that-runs-it) | hunt: the commit-msg hook reads comments with the comment string of the git that runs it |
| [§DF-squash-trailers](squash-trailers.md#df-squash-trailers-a-trailer-left-in-the-body-moves-into-the-trailer-block) | E2E r1: a trailer a squash left in the body moves into the trailer block |
| [§DF-trailer-past-divider](trailer-past-divider.md#df-trailer-past-divider-the-trailer-goes-past-a-----line-in-the-message) | E2E r2: the commit-msg trailer goes past a `---` line, where git parses it |
| [§DF-unenrolled-trailer](unenrolled-trailer.md#df-unenrolled-trailer-a-commit-no-scope-enrolls-follows-the-scope-that-recorded-its-work) | E2E r2: a commit in a worktree no scope enrolls follows the scope that recorded its work |
| [§DF-hook-unreadable-scope](hook-unreadable-scope.md#df-hook-unreadable-scope-a-binding-lost-to-an-unreadable-scope-is-reported-not-silent) | E2E r2: a binding the commit-msg hook loses to an unreadable scope is reported on stderr |
| [§DF-tags-held-as-themselves](tags-held-as-themselves.md#df-tags-held-as-themselves-an-annotated-tag-is-held-as-the-object-it-is) | I49: an annotated tag is held as itself, never peeled |
| [§DF-loss-is-a-gap](loss-is-a-gap.md#df-loss-is-a-gap-a-recorded-loss-stays-a-gap-in-every-answer-that-reaches-it) | D10: a recorded loss stays a `loss` gap in trace |
| [§DF-unlisted-directory-is-lost](unlisted-directory-is-lost.md#df-unlisted-directory-is-lost-a-directory-whose-entries-cannot-be-listed-is-lost-never-held-empty) | E2E-r3: a directory whose entries cannot be listed is lost, never held empty |
| [§DF-no-producer-is-partial](no-producer-is-partial.md#df-no-producer-is-partial-a-scope-with-no-producer-source-never-answers-complete) | D25: a scope with no producer source never answers complete |
| [§DF-held-is-an-answer](held-is-an-answer.md#df-held-is-an-answer-anything-held-is-an-answer) | D39: anything held is an answer, `partial` with `work_unknown` when it reaches no work |
| [§DF-coverage-per-subject](coverage-per-subject.md#df-coverage-per-subject-coverage-is-graded-per-subject) | D40: coverage is graded per subject; one present row never covers another |
| [§DF-newest-capture](newest-capture.md#df-newest-capture-the-newest-capture-is-the-artifacts) | E2E r2: the newest reached record naming a top-level directory gives its artifacts |
| [§DF-newest-coverage](newest-coverage.md#df-newest-coverage-the-newest-observation-is-the-coverage) | the newest reached record's rows are a `(subject, source)`'s coverage |
| [§DF-link-endpoints](link-endpoints.md#df-link-endpoints-a-link-joins-two-different-entities-histor-can-name) | E2E #56: link endpoints histor can name, never a self-relation |
| [§DF-link-git-without-format](link-git-without-format.md#df-link-git-without-format-forty-digits-without-a-format-name-a-held-sha-256-commit-before-a-sha-1-oid) | hunt: forty digits without a format name a held SHA-256 commit before a SHA-1 oid |
| [§DF-scope-candidates](scope-candidates.md#df-scope-candidates-a-cross-scope-ambiguity-lists-the-scopes) | E2E #58: a cross-scope ambiguity lists the scopes |
| [§DF-error-candidates](error-candidates.md#df-error-candidates-candidates-are-for-the-selector-alone) | E2E #59: candidates are for the selector alone |
| [§DF-selector-hints](selector-hints.md#df-selector-hints-a-malformed-selector-names-the-form-it-came-closest-to) | E2E #60: a malformed selector names the form it came closest to |
| [§DF-declared-aliases](declared-aliases.md#df-declared-aliases-a-forge-repository-is-an-alias-the-owner-declares) | E2E r1: a forge repository is an alias the owner declares; init reads no remote |
| [§DF-option-values](option-values.md#df-option-values-an-option-value-is-checked-against-the-form-the-option-takes) | E2E r1: an option value is refused naming the option's form |
| [§DF-scope-unknown](scope-unknown.md#df-scope-unknown-an-unknown-name-is-a-usage-error-a-missing-vault-is-not) | E2E #61: an unknown scope name is exit 2, a missing vault exit 1 |
| [§DF-noop-receipt](noop-receipt.md#df-noop-receipt-a-repeat-reports-the-receipt-the-first-call-reported) | E2E #62: a repeat reports the receipt the first call reported |
| [§DF-restore-held-bytes](restore-held-bytes.md#df-restore-held-bytes-restore-exports-what-is-held-with-or-without-a-work) | D39: restore exports what is held, with or without a work |
| [§DF-custodian-tips](custodian-tips.md#df-custodian-tips-custodian-tips-are-read-where-the-custodian-holds-them) | Custodian tips are read at the custodian's locator, never in the checkout |
| [§DF-restore-unsafe-symlinks](restore-unsafe-symlinks.md#df-restore-unsafe-symlinks-restore-omits-an-unsafe-symlink-and-continues) | D11: restore omits an unsafe symlink and continues |
| [§DF-workspace-selector](workspace-selector.md#df-workspace-selector-a-disposals-workspace-target-is-a-selector) | D30: a disposal's workspace target is a selector |
| [§DF-git-modes](git-modes.md#df-git-modes-file-modes-follow-git-and-an-empty-directory-is-an-entry) | File modes follow git; an empty directory is an entry |
| [§DF-disposal-latest](disposal-latest.md#df-disposal-latest-a-disposal-restores-as-the-worktree-it-was) | A disposal restores as the worktree it was |
| [§DF-unlocated-session-is-reported](unlocated-session-is-reported.md#df-unlocated-session-is-reported-keep---all-reports-a-session-it-cannot-locate) | D41: `keep --all` reports a session it cannot locate |
| [§DF-session-harness-is-the-family](session-harness-is-the-family.md#df-session-harness-is-the-family-a-session-is-named-by-its-harness-family-not-its-agent-slot) | A session is named by its harness family, not its agent slot |
| [§DF-runs-from-accounting](runs-from-accounting.md#df-runs-from-accounting-a-root-establishes-its-runs-and-their-tasks-as-run-attributes) | A root establishes its runs; tasks are run attributes |
| [§DF-session-names-its-tasks](session-names-its-tasks.md#df-session-names-its-tasks-a-session-names-the-tasks-it-ran-and-a-model-row-its-sessions-in-text) | E2E r2: a session names the tasks it ran; text model rows list their sessions |
| [§DF-runs-from-run-reports](runs-from-run-reports.md#df-runs-from-run-reports-a-run-named-only-by-its-run-report-is-still-a-run) | A run named only by its run report is still a run |
| [§DF-models-from-accounting](models-from-accounting.md#df-models-from-accounting-a-roots-invocation-records-are-its-model-rows) | A root's invocation records are its model rows |
| [§DF-model-row-names-its-run](model-row-names-its-run.md#df-model-row-names-its-run-a-model-row-names-the-run-or-root-it-counts) | R3: a model row names the run or root it counts |
| [§DF-served-models](served-models.md#df-served-models-a-model-row-names-the-model-that-served-it) | attribution E2E: a model row names the model that served it |
| [§DF-served-model-read-as-it-passes](served-model-read-as-it-passes.md#df-served-model-read-as-it-passes-a-transcript-line-is-read-for-its-model-as-its-bytes-pass) | A transcript line is read for its model as its bytes pass |
| [§DF-bound-root-is-part-of-its-work](bound-root-is-part-of-its-work.md#df-bound-root-is-part-of-its-work-a-root-bound-by-begin-is-part-of-its-work) | D16: a root bound by `begin` is `part-of` its work |
| [§DF-sessions-located-by-id](sessions-located-by-id.md#df-sessions-located-by-id-a-session-without-a-transcript-path-is-located-by-its-native-id) | D41: a session without a transcript path is located by its native id |
| [§DF-secret-transcript-is-not-taken](secret-transcript-is-not-taken.md#df-secret-transcript-is-not-taken-a-transcript-that-is-a-secrets-file-is-never-taken) | a transcript that is a secrets file is never taken |
| [§DF-session-named-once](session-named-once.md#df-session-named-once-a-session-several-records-name-is-held-from-the-one-that-locates-it) | A session several records name is held from the one that locates it |
| [§DF-session-part-of-every-naming-root](session-part-of-every-naming-root.md#df-session-part-of-every-naming-root-every-root-that-names-a-session-relates-it) | E2E r3: every root that names a session relates it |
| [§DF-session-tasks-from-naming-root](session-tasks-from-naming-root.md#df-session-tasks-from-naming-root-a-session-takes-its-tasks-from-the-root-it-is-part-of) | E2E r3: a session takes its tasks from the root it is part-of |
| [§DF-special-transcript-is-not-opened](special-transcript-is-not-opened.md#df-special-transcript-is-not-opened-a-transcript-that-is-not-a-regular-file-is-never-opened) | E2E r3: a transcript that is not a regular file is never opened |
| [§DF-linked-transcript-is-held](linked-transcript-is-held.md#df-linked-transcript-is-held-a-transcript-reached-through-a-symbolic-link-is-held-with-the-bytes-it-leads-to) | A transcript reached through a symbolic link is held with the bytes it leads to |
| [§DF-origin-needs-rhei](origin-needs-rhei.md#df-origin-needs-rhei-a-scope-holds-a-rhei-root-only-when-it-enrolls-rhei) | E2E r3: a scope holds a rhei root only when it enrolls rhei |
| [§DF-held-session-source-may-vanish](held-session-source-may-vanish.md#df-held-session-source-may-vanish-a-held-sessions-vanished-transcript-blocks-nothing) | R2-confirm: a held session's vanished transcript blocks nothing |
| [§DF-whole-session](whole-session.md#df-whole-session-a-session-is-held-whole-its-transcript-and-the-directory-beside-it) | R3: a session is held whole, its transcript and the directory beside it |
| [§DF-subagent-is-part-of-its-session](subagent-is-part-of-its-session.md#df-subagent-is-part-of-its-session-a-subagents-transcript-is-held-as-part-of-its-session) | attribution E2E: a subagent's transcript is held as part of its session |
| [§DF-unreadable-session-file-is-a-gap](unreadable-session-file-is-a-gap.md#df-unreadable-session-file-is-a-gap-a-session-file-histor-cannot-read-is-a-gap-of-its-session) | attribution E2E: a session file histor cannot read is a gap of its session |
| [§DF-relative-store-path-names-none](relative-store-path-names-none.md#df-relative-store-path-names-none-a-relative-transcript-path-names-no-transcript) | a relative transcript path names no transcript |
| [§DF-held-blame](held-blame.md#df-held-blame-a-line-query-by-logical-repository-blames-the-held-revision) | D24: a line query by logical repository blames the held revision |
| [§DF-dirty-line-note](dirty-line-note.md#df-dirty-line-note-a-line-blamed-at-head-says-when-the-checkouts-file-differs) | R3: a line blamed at `HEAD` says when the checkout's file differs |
| [§DF-line-needs-repository](line-needs-repository.md#df-line-needs-repository-a-line-query-with-no-checkout-names-its-repository) | R4: a line query with no checkout names its repository |
| [§DF-trailer-joins](trailer-joins.md#df-trailer-joins-a-held-commits-trailer-joins-it-to-its-work) | E2E-2: a held commit's trailer joins it to its work |
| [§DF-reconcile-keeps-trailered-commits](reconcile-keeps-trailered-commits.md#df-reconcile-keeps-trailered-commits-keep---all-holds-the-commits-that-carry-a-work-the-scope-holds) | R2-9: keep --all holds the commits that carry a work the scope holds |
| [§DF-reconcile-reasks-unmerged-prs](reconcile-reasks-unmerged-prs.md#df-reconcile-reasks-unmerged-prs-keep---all-asks-the-forge-again-for-each-held-pull-request-not-yet-merged) | E2E r3: keep --all asks the forge again for each held pull request not yet merged |
| [§DF-pr-joins](pr-joins.md#df-pr-joins-a-kept-pull-requests-block-joins-it-to-its-works) | E2E-3: a kept pull request's block joins it to its works |
| [§DF-keep-work-is-recorded](keep-work-is-recorded.md#df-keep-work-is-recorded-keep---work-records-the-work-it-names-on-first-use-as-before) | attribution attack: keep --work records the work it names, on first use as before |
| [§DF-pr-commits-are-part-of-it](pr-commits-are-part-of-it.md#df-pr-commits-are-part-of-it-a-pull-requests-commits-are-part-of-it-so-its-answer-names-every-work-behind-them) | attribution attack: a pull request's commits are part of it, so its answer names every work behind them |
| [§DF-each-work-is-graded-on-its-own](each-work-is-graded-on-its-own.md#df-each-work-is-graded-on-its-own-each-work-of-an-answer-is-graded-on-its-own-rows) | attribution attack: each work of an answer is graded on its own rows |
| [§DF-pr-works-follow-the-newest-observation](pr-works-follow-the-newest-observation.md#df-pr-works-follow-the-newest-observation-a-pull-requests-works-follow-its-declarations-and-its-newest-block-never-an-older-one) | attribution attack: a pull request's works follow its declarations and its newest block, never an older one |
| [§DF-pr-commit-is-entered-from-the-pr](pr-commit-is-entered-from-the-pr.md#df-pr-commit-is-entered-from-the-pr-a-pull-request-reaches-its-commits-and-a-commit-never-reaches-the-pull-requests-that-carry-it) | attribution attack: a pull request reaches its commits, and a commit never reaches the pull requests that carry it |
| [§DF-unlisted-commits-are-a-gap](unlisted-commits-are-a-gap.md#df-unlisted-commits-are-a-gap-a-pull-request-whose-commits-the-keep-could-not-list-is-a-gap-and-its-last-listing-stands) | attribution attack: a pull request whose commits the keep could not list is a gap, and its last listing stands |
| [§DF-a-work-is-recorded-by-a-policy](a-work-is-recorded-by-a-policy.md#df-a-work-is-recorded-by-a-policy-a-work-is-recorded-only-by-a-record-that-retains-a-policy) | attribution attack: a work is recorded only by a record that retains a policy |
| [§DF-a-block-join-is-entered-from-the-pr](a-block-join-is-entered-from-the-pr.md#df-a-block-join-is-entered-from-the-pr-a-work-never-reaches-a-pull-request-through-that-pull-requests-block) | attribution attack: a work never reaches a pull request through that pull request's block |
| [§DF-named-session-is-graded](named-session-is-graded.md#df-named-session-is-graded-a-session-an-invocation-record-names-is-graded-whether-or-not-a-capture-holds-it) | attribution attack: a session an invocation record names is graded whether or not a capture holds it |
| [§DF-transcript-names-its-session](transcript-names-its-session.md#df-transcript-names-its-session-a-transcript-holds-its-session-only-when-its-bytes-name-the-session) | attribution attack: a transcript holds its session only when its bytes name the session |
| [§DF-transcript-chosen-by-its-start-record](transcript-chosen-by-its-start-record.md#df-transcript-chosen-by-its-start-record-among-copies-of-a-transcript-the-sessions-own-is-held-or-none) | attribution attack: among copies of a transcript, the session's own is held, or none |
| [§DF-model-matches-its-start-record](model-matches-its-start-record.md#df-model-matches-its-start-record-an-invocation-record-whose-model-its-start-record-did-not-hand-is-a-gap) | attribution attack: an invocation record whose model its start record did not hand is a gap |
| [§DF-held-record-is-not-rewritten](held-record-is-not-rewritten.md#df-held-record-is-not-rewritten-an-invocation-record-held-with-other-bytes-before-is-a-conflict-and-the-first-bytes-stay-its-rows) | attribution attack: an invocation record held with other bytes before is a conflict, and the first bytes stay its rows |
| [§DF-unrecorded-session-is-kept-for-its-work](unrecorded-session-is-kept-for-its-work.md#df-unrecorded-session-is-kept-for-its-work-a-session-no-accounting-names-is-kept-when-a-keep-names-its-work-and-answers-for-it-as-unrecorded) | attribution attack: a session no accounting names is kept when a keep names its work, and answers for it as `unrecorded` |
| [§DF-held-record-is-not-moved](held-record-is-not-moved.md#df-held-record-is-not-moved-an-invocation-record-gone-from-its-path-or-held-again-at-another-is-a-conflict) | attribution attack review: an invocation record gone from its path, or held again at another, is a conflict |
| [§DF-transcript-inside-its-start-record](transcript-inside-its-start-record.md#df-transcript-inside-its-start-record-a-transcript-its-start-record-rules-out-is-none-of-the-sessions) | attribution attack review: a transcript its start record rules out is none of the session's |
| [§DF-held-transcript-is-judged](held-transcript-is-judged.md#df-held-transcript-is-judged-a-held-capture-answers-for-a-session-only-while-its-bytes-are-the-sessions) | attribution attack review: a held capture answers for a session only while its bytes are the session's |
| [§DF-unrecorded-session-resolves-to-its-work](unrecorded-session-resolves-to-its-work.md#df-unrecorded-session-resolves-to-its-work-a-session-resolves-to-the-scope-naming-it-and-only-then-to-the-scope-recording-its-work) | attribution attack review: a session resolves to the scope naming it, and only then to the scope recording its work |
| [§DF-record-names-its-own-start-record](record-names-its-own-start-record.md#df-record-names-its-own-start-record-an-invocation-record-is-judged-by-its-own-start-record-and-one-that-names-none-or-anothers-is-a-gap) | attribution attack review: an invocation record is judged by its own start record, and one that names none or another's is a gap |
| [§DF-forge-query](forge-query.md#df-forge-query-an-online-pull-request-is-asked-of-the-forges-graphql-api) | E2E-22: an online pull request is asked of the forge's GraphQL API |
| [§DF-merge-styles](merge-styles.md#df-merge-styles-every-commit-a-merged-pull-request-landed-lands-it) | E2E-23: every commit a merged pull request landed lands it |
| [§DF-rebase-copies](rebase-copies.md#df-rebase-copies-a-rebase-merge-is-read-from-its-copies-whatever-its-base-did) | attribution E2E: a rebase merge is read from its copies, whatever its base did |
| [§DF-every-landed-revision-is-named](every-landed-revision-is-named.md#df-every-landed-revision-is-named-the-pr-block-names-every-revision-that-lands) | attribution E2E: the PR block names every revision that lands |
| [§DF-landing-without-base](landing-without-base.md#df-landing-without-base-a-landing-the-checkout-cannot-tell-is-a-gap) | R2-28: a landing the checkout cannot tell is a gap |
| [§DF-pr-json-names-its-target](pr-json-names-its-target.md#df-pr-json-names-its-target-a-pull-request-object-is-held-only-under-the-pull-request-it-describes) | E2E r3: a pull-request object is held only under the pull request it describes |
| [§DF-noop-rewrite-supersedes-nothing](noop-rewrite-supersedes-nothing.md#df-noop-rewrite-supersedes-nothing-a-rewrite-that-changed-nothing-declares-no-predecessor) | E2E r3: a rewrite that changed nothing declares no predecessor |
| [§DF-landing-names-the-lack](landing-names-the-lack.md#df-landing-names-the-lack-keep-names-what-an-undetermined-landing-lacks) | E2E r3: keep names what an undetermined landing lacks |
| [§DF-observed-refs](observed-refs.md#df-observed-refs-a-revision-records-the-refs-it-was-observed-under) | E2E-43: a revision records the refs it was observed under |
| [§DF-pr-node](pr-node.md#df-pr-node-a-pull-requests-node-says-when-it-merged-and-from-which-head) | E2E-81: a pull request's node says when it merged and from which head |
| [§DF-pr-title](pr-title.md#df-pr-title-a-pull-requests-node-names-its-title) | E2E r2: a pull request's node names its title |
| [§DF-unheld-is-reached](unheld-is-reached.md#df-unheld-is-reached-an-unheld-observation-is-reached-through-its-target) | E2E round 1: an unheld observation is reached through its target |
| [§DF-line-blame-runs](line-blame-runs.md#df-line-blame-runs-a-line-answer-maps-each-run-of-lines-to-its-revision) | E2E round 1: a line answer maps each run of lines to its revision |
| [§DF-blame-defaults](blame-defaults.md#df-blame-defaults-a-line-is-blamed-with-gits-defaults-whatever-the-checkout-configures) | E2E round 3: a line is blamed with git's defaults, whatever the checkout configures |
| [§DF-unheld-cut](unheld-cut.md#df-unheld-cut-a-cut-no-authorized-chain-holds-is-refused) | E2E round 3: a cut no authorized chain holds is refused |
| [§DF-staging-reclaimed](staging-reclaimed.md#df-staging-reclaimed-the-locks-next-holder-reclaims-staging) | D74: the lock's next holder reclaims `tmp/` staging |
| [§DF-abandoned-work](abandoned-work.md#df-abandoned-work-a-closed-pull-request-reads-as-no-landing-observed) | E2E: a closed pull request reads as no landing observed |
| [§DF-heads-need-review](heads-need-review.md#df-heads-need-review-every-produced-head-is-graded-on-its-own-review) | E2E: every produced head is graded on its own review |
| [§DF-landed-copy-is-graded-through-its-head](landed-copy-is-graded-through-its-head.md#df-landed-copy-is-graded-through-its-head-a-landed-copy-is-graded-on-the-review-of-the-head-it-merged-from) | E2E round 2: a landed copy is graded on the review of the head it merged from |
| [§DF-carried-commit-is-graded-through-its-head](carried-commit-is-graded-through-its-head.md#df-carried-commit-is-graded-through-its-head-a-commit-a-held-bundle-carries-is-graded-on-the-review-of-that-bundles-target) | E2E round 3: a commit a held bundle carries is graded on the review of that bundle's target |
| [§DF-work-landing-is-graded-through-its-heads](work-landing-is-graded-through-its-heads.md#df-work-landing-is-graded-through-its-heads-a-copy-that-lands-a-work-is-graded-on-the-reviews-of-that-works-heads) | E2E round 3: a copy that lands a work is graded on the reviews of that work's heads |
| [§DF-role-is-not-a-verdict](role-is-not-a-verdict.md#df-role-is-not-a-verdict-a-review-recorded-by-role-has-no-verdict) | E2E round 2: a review recorded by role has no verdict |
| [§DF-bound-root-must-exist](bound-root-must-exist.md#df-bound-root-must-exist-a-bound-root-the-child-removed-is-a-failed-capture) | A bound root the child removed is a failed capture |
| [§DF-launch-report](launch-report.md#df-launch-report-a-launch-reports-its-custody-in-its-report-not-on-stdout) | A launch reports its custody in its report, not on stdout |
| [§DF-bundle-carries](bundle-carries.md#df-bundle-carries-a-bundle-holds-every-commit-it-carries) | E2E round 1: a bundle holds every commit it carries |
| [§DF-nested-archive-containment](nested-archive-containment.md#df-nested-archive-containment-a-tar-inside-a-kept-tar-registers-its-members) | E2E-R1: a tar inside a kept tar registers its members |
| [§DF-unlistable-archive-members](unlistable-archive-members.md#df-unlistable-archive-members-a-tar-with-a-sparse-member-is-refused) | E2E-R2: a tar with a sparse member is refused |
| [§DF-bundle-containment](bundle-containment.md#df-bundle-containment-a-held-bundle-registers-its-blobs) | E2E-R1: a held bundle registers its blobs |
| [§DF-absent-evidence-is-a-gap](absent-evidence-is-a-gap.md#df-absent-evidence-is-a-gap-a-root-that-recorded-nothing-is-a-gap-not-not_applicable) | legacy prompts: a root that recorded no prompt or invocation is a `gap`, not `not_applicable` |
| [§DF-unreadable-invocation-is-reported](unreadable-invocation-is-reported.md#df-unreadable-invocation-is-reported-an-invocation-record-histor-cannot-read-is-reported-never-skipped) | D41: an invocation record histor cannot read is reported, never skipped |
| [§DF-record-read-as-held](record-read-as-held.md#df-record-read-as-held-a-roots-record-names-what-its-held-bytes-name) | A root's record names what its held bytes name |
| [§DF-uncovered-agent-task-is-a-gap](uncovered-agent-task-is-a-gap.md#df-uncovered-agent-task-is-a-gap-an-agent-task-no-invocation-record-covers-is-a-named-accounting-gap) | an agent task no invocation record covers is a named accounting gap |
| [§DF-member-evidence-from-the-project](member-evidence-from-the-project.md#df-member-evidence-from-the-project-a-panta-member-holds-its-own-records-from-its-projects-runtime) | H1': a Panta member holds its own records from its project's runtime |
| [§DF-pr-head-is-a-head](pr-head-is-a-head.md#df-pr-head-is-a-head-a-pull-requests-head-is-a-head-of-every-work-it-is-part-of) | H2: a pull request's head is a head of every work it is part of |
| [§DF-every-invocation-has-its-start-record](every-invocation-has-its-start-record.md#df-every-invocation-has-its-start-record-rhei-prompts-is-graded-per-agent-invocation) | rhei-prompts is graded per agent invocation: one with no start record is a gap |
| [§DF-unnamed-session-is-a-gap](unnamed-session-is-a-gap.md#df-unnamed-session-is-a-gap-an-agent-invocation-that-names-no-session-is-a-gap) | H3: an agent invocation that names no session is a gap |
| [§DF-vanished-root-file-is-omitted](vanished-root-file-is-omitted.md#df-vanished-root-file-is-omitted-a-rhei-roots-file-gone-before-it-is-read-is-omitted-not-lost) | H4: a rhei root's file gone before it is read is omitted, not lost |
| [§DF-empty-id-names-none](empty-id-names-none.md#df-empty-id-names-none-an-empty-id-in-a-rhei-record-names-nothing) | an empty id in a rhei record names nothing |
| [§DF-unheld-revision-restore](unheld-revision-restore.md#df-unheld-revision-restore-a-revision-no-record-holds-is-a-gap-not-a-receipt) | A revision no record holds is a gap, not a receipt |
| [§DF-restore-forge](restore-forge.md#df-restore-forge-a-held-forge-observation-restores-under-forge) | A held forge observation restores under `forge/` |
| [§DF-restore-code-gaps](restore-code-gaps.md#df-restore-code-gaps-a-code-id-no-repo-holds-is-a-gap-that-never-refuses) | A code id no `repo/` holds is a gap that never refuses |
| [§DF-oldest-holder](oldest-holder.md#df-oldest-holder-a-revision-the-walk-reaches-is-held-by-the-oldest-record-that-holds-it) | E2E round 2: a revision the walk reaches is held by the oldest record that holds it |
| [§DF-restore-run-from-evidence](restore-run-from-evidence.md#df-restore-run-from-evidence-a-restored-file-names-only-the-run-its-evidence-ties-it-to) | A restored file names only the run its evidence ties it to |
| [§DF-restore-workspace-base](restore-workspace-base.md#df-restore-workspace-base-a-restored-disposal-names-the-commit-its-files-apply-to) | A restored disposal names the commit its files apply to |
| [§DF-restore-path-b64](restore-path-b64.md#df-restore-path-b64-a-restored-file-keeps-its-own-row-whatever-its-name) | A restored file keeps its own row, whatever its name |
| [§DF-restore-staging-reclaimed](restore-staging-reclaimed.md#df-restore-staging-reclaimed-a-dead-restores-staging-is-reclaimed-by-the-next-restore) | A dead restore's staging is reclaimed by the next restore |
| [§DF-restore-long-names](restore-long-names.md#df-restore-long-names-a-name-too-long-for-a-file-falls-back-to-a-cut-and-a-hash) | A name too long for a file falls back to a cut and a hash |
| [§DF-store-scope](store-scope.md#df-store-scope-a-write-never-lands-in-another-scopes-vault) | E2E r1: a write never lands in another scope's vault |
| [§DF-corrupt-is-not-missing](corrupt-is-not-missing.md#df-corrupt-is-not-missing-a-corrupt-object-is-named-as-corruption) | E2E r1: a corrupt object is named as corruption, and a repeat keep repairs it |
| [§DF-queried-record-is-reached](queried-record-is-reached.md#df-queried-record-is-reached-a-record-the-query-names-is-reached) | E2E r2: a record the query names is reached, so an erased tree is a gap, not `no_record` |
| [§DF-erase-crash-leftover](erase-crash-leftover.md#df-erase-crash-leftover-erase-removes-the-bytes-a-crash-left-behind) | E2E r2: erase removes the bytes a crash left behind |
| [§DF-verifier-path](verifier-path.md#df-verifier-path-the-witness-verifier-is-pinned-by-absolute-path) | E2E r2: the witness verifier is pinned by absolute path |
| [§DF-verifier-not-run](verifier-not-run.md#df-verifier-not-run-a-verifier-that-cannot-be-started-leaves-the-witness-unavailable) | E2E r2: a verifier that cannot be started leaves the witness unavailable |
| [§DF-verify-covers-the-walk](verify-covers-the-walk.md#df-verify-covers-the-walk-a-selector-verifies-what-its-walk-reaches) | E2E r2: a selector verifies what its walk reaches |
| [§DF-unplaced-witness](unplaced-witness.md#df-unplaced-witness-a-given-checkpoint-is-always-read-even-without-a-chain) | E2E r2: a given checkpoint is always read, even without a chain |
| [§DF-witness-endpoint-last-line](witness-endpoint-last-line.md#df-witness-endpoint-last-line-publication-reads-an-endpoint-as-verify-reads-it) | Bug hunt: publication reads a witness endpoint as verify reads it |
| [§DF-append-rebuilds-index](append-rebuilds-index.md#df-append-rebuilds-index-every-append-leaves-the-index-current) | E2E r2: every append leaves the index current |
| [§DF-no-vault](no-vault.md#df-no-vault-a-directory-without-vault_format-or-head-is-no-vault) | E2E r2: a directory without `VAULT_FORMAT` or `HEAD` is no vault |
| [§DF-zero-distance-is-reached](zero-distance-is-reached.md#df-zero-distance-is-reached-a-commit-held-at-zero-distance-is-reached-through-its-item) | E2E r2: a commit held at zero distance is reached through its item |
| [§DF-works-are-not-crossed](works-are-not-crossed.md#df-works-are-not-crossed-the-walk-never-passes-through-a-work-into-another-work) | E2E r2: the walk never passes through a work into another work |
| [§DF-any-checkout](any-checkout.md#df-any-checkout-a-line-query-blames-in-any-readable-checkout) | E2E r2: a line query blames in any readable checkout |
| [§DF-shallow-code-base](shallow-code-base.md#df-shallow-code-base-a-shallow-code-base-supplies-the-bases-it-holds) | E2E r3: a shallow code base supplies the bases it holds |
| [§DF-terminal-signals](terminal-signals.md#df-terminal-signals-begin-does-not-forward-what-the-terminal-already-sent-the-child) | E2E r3: begin does not forward a signal the terminal already sent the child |
| [§DF-home-copy](home-copy.md#df-home-copy-one-checked-custody-copy-at-home-before-confinement) | Decision (agora histor-server, V-A01, V-A02, V-A04): one checked custody copy at home, before confinement |
| [§DF-replica-verb](replica-verb.md#df-replica-verb-replica-is-a-thirteenth-verb-in-the-one-binary) | Decision (agora histor-server, V-A08): `replica` is a thirteenth verb, in the one binary |
| [§DF-replica-policy-kinds](replica-policy-kinds.md#df-replica-policy-kinds-each-record-kind-carries-a-policy-exactly-where-histors-writer-puts-one) | Decision (agora histor-server, V-A13, V-C14, V-C05): each record kind carries a policy exactly where histor's writer puts one |
| [§DF-replica-signed-ack](replica-signed-ack.md#df-replica-signed-ack-an-erasure-reaches-home-only-by-a-signed-acknowledgement-the-sender-verifies) | Decision (agora histor-server, V-A16): an erasure reaches home only by a signed acknowledgement the sender verifies |
| [§DF-replica-hold](replica-hold.md#df-replica-hold-new-records-wait-a-day-from-the-senders-first-sight-of-them) | Decision (agora histor-server, V-A18): new records wait a day from the sender's first sight of them |
| [§DF-replica-ledger-is-a-report](replica-ledger-is-a-report.md#df-replica-ledger-is-a-report-the-homes-ledger-reports-sessions-and-proves-nothing) | Decision (agora histor-server, V-A15): the home's ledger reports sessions and proves nothing |
| [§DF-replica-commit-unit](replica-commit-unit.md#df-replica-commit-unit-home-commits-one-record-at-a-time-with-the-erasures-it-needs) | Decision (agora histor-server, V-A10, V-A11): home commits one record at a time, with the erasures it needs |
| [§DF-replica-epochs](replica-epochs.md#df-replica-epochs-recovery-opens-a-new-epoch-and-erasures-carry-forward) | Decision (agora histor-server, V-A19, V-C11, V-C12, V-C13, V-C18, V-D05, V-D09): recovery opens a new epoch, and erasures carry forward |

This index is navigational — citations should target the decision ID directly, never this file.
