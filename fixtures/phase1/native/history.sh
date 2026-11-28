#!/bin/sh
# The native pack's repository, built in ./app with SHA-256 object ids: a
# base on main, a change reviewed at `reviewed` (A), and its amended successor
# on `work` (C). Synthetic: fixed identities and dates.
set -eu
export GIT_AUTHOR_NAME="Synthetic Author" GIT_AUTHOR_EMAIL="author@example.invalid"
export GIT_COMMITTER_NAME="Synthetic Committer" GIT_COMMITTER_EMAIL="committer@example.invalid"
at() { export GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1"; }
git init -q -b main --object-format=sha256 app
cd app
printf 'hello\n' > hello.txt
git add hello.txt
at 2026-01-01T00:00:00Z
git commit -q -m "Say hello"
git checkout -q -b work
printf 'hello\nwave\n' > hello.txt
at 2026-01-01T01:00:00Z
git commit -q -am "Teach hello to wave"
git branch reviewed
printf 'hello\nwave, politely\n' > hello.txt
at 2026-01-01T02:00:00Z
git commit -q --amend -am "Teach hello to wave"
