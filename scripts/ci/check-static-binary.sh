#!/usr/bin/env bash
# Checks that a Linux release binary is for the right architecture, is statically linked and reports
# the crate's version. Prints its size. It reads the file itself, because macOS has no readelf.
# A binary for another machine runs in qemu if that is there. If not, only the version inside the
# file is checked.
# Usage: check-static-binary.sh <path to scm> [<target>]
set -euo pipefail

binary=$1
target=${2:-x86_64-unknown-linux-musl}

fail() {
    echo "$1" >&2
    exit 1
}

# Prints the numbers of <size> bytes each that are at <offset>, one on a line.
numbers() {
    od -An -v -t "u$1" -j "$2" -N "$3" "$binary" | tr -s ' \t' '\n' | sed '/^$/d'
}

# The numbers of the ELF format: https://refspecs.linuxfoundation.org/elf/gabi4+/contents.html
case "$target" in
    x86_64-unknown-linux-musl) machine=62 ;;
    aarch64-unknown-linux-musl) machine=183 ;;
    *) fail "no check for the target $target" ;;
esac
architecture=${target%%-*}

# 64 bits and little-endian.
[ "$(numbers 1 0 6 | tr '\n' ' ')" = "127 69 76 70 2 1 " ] ||
    fail "$binary is not a Linux binary with 64 bits"
found=$(numbers 2 18 2)
[ "$found" = "$machine" ] ||
    fail "$binary is for the machine number $found, expected $machine for $architecture"

# A static binary asks for no program interpreter and no shared libraries.
headers=$(numbers 8 32 8)
size=$(numbers 2 54 2)
count=$(numbers 2 56 2)
[ "$count" -gt 0 ] || fail "$binary has no program headers"
index=0
while [ "$index" -lt "$count" ]; do
    header=$((headers + index * size))
    case "$(numbers 4 "$header" 4)" in
        3) fail "$binary is dynamically linked: it asks for a program interpreter" ;;
        2)
            offset=$(numbers 8 $((header + 8)) 8)
            length=$(numbers 8 $((header + 32)) 8)
            if numbers 8 "$offset" "$length" | paste - - |
                awk '$1 == 0 { ended = 1 } $1 == 1 && !ended { found = 1 } END { exit !found }'; then
                fail "$binary is dynamically linked: it needs shared libraries"
            fi
            ;;
    esac
    index=$((index + 1))
done

package=$(cargo pkgid --locked --package scm-cli)
expected=${package##*[@#]}
emulator=qemu-$architecture-static
if [ "$(uname -s) $(uname -m)" = "Linux $architecture" ]; then
    actual=$("$binary" --version)
elif [ "$(uname -s)" = Linux ] && command -v "$emulator" > /dev/null; then
    actual=$("$emulator" "$binary" --version)
else
    # What scm calls itself in a request.
    LC_ALL=C grep -a -F -q "scm-cli/$expected" "$binary" ||
        fail "$binary does not have the version $expected in it"
    actual="$expected (read from the file, because it cannot run here)"
fi
[ "${actual%% *}" = "$expected" ] || fail "scm --version printed '$actual', expected '$expected'"

# The arithmetic drops the spaces that the wc of macOS puts before the number.
size=$(($(wc -c < "$binary")))
echo "$binary is static, for $architecture, reports version $actual and has $size bytes"
