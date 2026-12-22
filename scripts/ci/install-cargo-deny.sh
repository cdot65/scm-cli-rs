#!/usr/bin/env bash
# Installs a checksum-pinned cargo-deny release binary into $CARGO_HOME/bin.
# Usage: install-cargo-deny.sh
set -euo pipefail

version=0.22.3
sha256=f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c
name=cargo-deny-$version-x86_64-unknown-linux-musl

download=$(mktemp -d)
trap 'rm -rf "$download"' EXIT
curl --proto '=https' --tlsv1.2 --retry 3 -fsSL -o "$download/$name.tar.gz" \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/$version/$name.tar.gz"
echo "$sha256  $download/$name.tar.gz" | sha256sum --check --strict
tar -xzf "$download/$name.tar.gz" -C "$download"
install -m 755 "$download/$name/cargo-deny" "$CARGO_HOME/bin/cargo-deny"
cargo deny --version
