#!/usr/bin/env bash
# Checks that a release binary runs, reports the crate's version and is statically linked.
# Prints its size.
# Usage: check-static-binary.sh <path to scm>
set -euo pipefail

binary=$1

package=$(cargo pkgid --locked --package scm-cli)
expected=${package##*[@#]}
actual=$("$binary" --version)
if [ "$actual" != "$expected" ]; then
    echo "scm --version printed '$actual', expected '$expected'" >&2
    exit 1
fi

# A static binary asks for no program interpreter and no shared libraries.
elf=$(readelf --wide --program-headers --dynamic "$binary")
if grep -E 'INTERP|\(NEEDED\)' <<< "$elf"; then
    echo "$binary is dynamically linked" >&2
    exit 1
fi

size=$(wc -c < "$binary")
echo "$binary is static, reports version $actual and has $size bytes"
