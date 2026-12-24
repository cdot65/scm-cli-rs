#!/usr/bin/env bash
# Checks that a release binary runs, reports the crate's version, is for Apple Silicon only and links
# only libraries that are part of macOS. Prints its size.
# Usage: check-macos-binary.sh <path to scm>
set -euo pipefail

binary=$1

package=$(cargo pkgid --locked --package scm-cli)
expected=${package##*[@#]}
actual=$("$binary" --version)
if [ "$actual" != "$expected" ]; then
    echo "scm --version printed '$actual', expected '$expected'" >&2
    exit 1
fi

architectures=$(lipo -archs "$binary")
if [ "$architectures" != arm64 ]; then
    echo "$binary is built for '$architectures', expected 'arm64'" >&2
    exit 1
fi

# The first line names the binary itself. Everything links libSystem, so an empty list is an error.
libraries=$(otool -L "$binary" | tail -n +2)
if [ -z "$libraries" ]; then
    echo "cannot read which libraries $binary links" >&2
    exit 1
fi
if other=$(grep -vE '^[[:space:]]+(/usr/lib/|/System/Library/)' <<< "$libraries"); then
    printf '%s links libraries that are not part of macOS:\n%s\n' "$binary" "$other" >&2
    exit 1
fi

# The arithmetic drops the spaces that this wc puts before the number.
size=$(($(wc -c < "$binary")))
echo "$binary is an arm64 binary, links only system libraries, reports version $actual and has $size bytes"
