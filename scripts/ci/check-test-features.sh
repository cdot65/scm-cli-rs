#!/usr/bin/env bash
# Checks that `cargo test --workspace --exclude scm-cli-sdk-tests` builds scm, and the crates that
# use its library, with the same SDK features as a release. Cargo merges the features that every
# crate it builds together asks for, so a test could pass on code that can do more than what ships.
set -euo pipefail

sdk_features() {
    cargo tree --locked "$@" --prefix none --format '{p} [{f}]' |
        sed -n 's/^\(scm-sdk v[^]]*\]\).*/\1/p' | sort -u
}

released=$(sdk_features --package scm-cli --edges normal,build)
tested=$(sdk_features --workspace --exclude scm-cli-sdk-tests --edges normal,build,dev)
if [ -z "$released" ] || [ "$released" != "$tested" ]; then
    printf 'the SDK differs between a release and the tests of scm:\nrelease: %s\ntests:   %s\n' \
        "$released" "$tested" >&2
    echo 'only scm-cli and scm-cli-sdk-tests may turn on SDK features' >&2
    exit 1
fi

echo "a release and the tests of scm both use $released"
