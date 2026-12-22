#!/usr/bin/env bash
# Installs a checksum-pinned rustup and one Rust toolchain for this job only, ignoring any Rust that
# the runner image already has. Later steps find cargo through GITHUB_PATH and GITHUB_ENV.
# Usage: install-rust.sh <toolchain> [rustup toolchain install options]
set -euo pipefail

rustup_version=1.29.4
rustup_sha256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
host=x86_64-unknown-linux-gnu

if [ "$(uname -m)" != x86_64 ]; then
    echo "this script pins the x86_64 rustup only; the machine is $(uname -m)" >&2
    exit 1
fi

toolchain=$1
shift

export CARGO_HOME="$RUNNER_TEMP/cargo"
export RUSTUP_HOME="$RUNNER_TEMP/rustup"
export RUSTUP_INIT_SKIP_PATH_CHECK=yes

download=$(mktemp -d)
trap 'rm -rf "$download"' EXIT
curl --proto '=https' --tlsv1.2 --retry 3 -fsSL -o "$download/rustup-init" \
    "https://static.rust-lang.org/rustup/archive/$rustup_version/$host/rustup-init"
echo "$rustup_sha256  $download/rustup-init" | sha256sum --check --strict
chmod +x "$download/rustup-init"
"$download/rustup-init" -y --no-modify-path --profile minimal --default-toolchain none

export PATH="$CARGO_HOME/bin:$PATH"
rustup set auto-self-update disable
rustup toolchain install "$toolchain" --profile minimal "$@"
rustup default "$toolchain"

echo "$CARGO_HOME/bin" >> "$GITHUB_PATH"
{
    echo "CARGO_HOME=$CARGO_HOME"
    echo "RUSTUP_HOME=$RUSTUP_HOME"
} >> "$GITHUB_ENV"
