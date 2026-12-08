#!/bin/sh
# Fails when the histor binary BINARY carries a failpoint: a
# `histor-failpoint:` marker, which every point compiles under the
# `failpoints` feature, or the name of the variable that triggers one. A
# release artifact must carry neither (FS-acceptance.7 item 2).
#
# Exit 0: no failpoint. Exit 1: a failpoint was found. Exit 2: usage.
set -eu

if [ "$#" -ne 1 ]; then
    echo "usage: $0 BINARY" >&2
    exit 2
fi
binary=$1
if [ ! -f "$binary" ]; then
    echo "$0: $binary: no such file" >&2
    exit 2
fi

found=0
for needle in 'histor-failpoint:' 'HISTOR_FAILPOINT'; do
    if LC_ALL=C grep -aqF -- "$needle" "$binary"; then
        echo "$binary carries $needle" >&2
        found=1
    fi
done
if [ "$found" -ne 0 ]; then
    exit 1
fi
echo "$binary carries no failpoint"
