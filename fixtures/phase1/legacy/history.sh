#!/bin/sh
# The legacy pack's repository, built in ./app: a fix reviewed at
# `reviewed-head`, main moving on, the fix rebased and landed as `issue-4`, and
# a later rename, so the fixed file is missing at HEAD. Synthetic: fixed
# identities and dates make every object id the same on every run.
set -eu
export GIT_AUTHOR_NAME="Synthetic Author" GIT_AUTHOR_EMAIL="author@example.invalid"
export GIT_COMMITTER_NAME="Synthetic Committer" GIT_COMMITTER_EMAIL="committer@example.invalid"
at() { export GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1"; }
git init -q -b main --object-format=sha1 app
cd app
mkdir lib
printf 'pub fn answer() -> u32 {\n    41\n}\n' > lib/answer.rs
git add lib
at 2026-01-01T00:00:00Z
git commit -q -m "Add the answer"
git checkout -q -b issue-4
printf 'pub fn answer() -> u32 {\n    42\n}\n' > lib/answer.rs
at 2026-01-01T01:00:00Z
git commit -q -am "Fix the answer (#4)"
git branch reviewed-head
git checkout -q main
printf 'An example.\n' > README
git add README
at 2026-01-01T02:00:00Z
git commit -q -m "Add a README"
git checkout -q issue-4
export GIT_COMMITTER_DATE=2026-01-01T03:00:00Z
git rebase -q main
git checkout -q main
git merge -q --ff-only issue-4
git mv lib/answer.rs lib/answers.rs
at 2026-01-01T04:00:00Z
git commit -q -m "Rename the answer"
