#!/usr/bin/env bash
# Installs a checksum-pinned rustup and one Rust toolchain for this job only, ignoring any Rust that
# the runner image already has. Later steps find cargo through GITHUB_PATH and GITHUB_ENV.
# Works on Linux on x86-64 and on macOS on Apple Silicon, with the bash 3.2 that macOS has.
# Usage: install-rust.sh <toolchain> [rustup toolchain install options]
set -euo pipefail

rustup_version=1.29.4
case "$(uname -sm)" in
    "Linux x86_64")
        host=x86_64-unknown-linux-gnu
        rustup_sha256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
        sha256_check=(sha256sum --check --strict)
        ;;
    "Darwin arm64")
        host=aarch64-apple-darwin
        rustup_sha256=217d1f3386b158fa54c14e234bf59b060abfb955d511e2603e94ace0467796f8
        sha256_check=(shasum -a 256 --check --strict)
        ;;
    *)
        echo "this script pins no rustup for $(uname -sm)" >&2
        exit 1
        ;;
esac

toolchain=$1
shift

export CARGO_HOME="$RUNNER_TEMP/cargo"
export RUSTUP_HOME="$RUNNER_TEMP/rustup"
export RUSTUP_INIT_SKIP_PATH_CHECK=yes

download=$(mktemp -d "$RUNNER_TEMP/rustup-init.XXXXXX")
trap 'rm -rf "$download"' EXIT
curl --proto '=https' --tlsv1.2 --retry 3 -fsSL -o "$download/rustup-init" \
    "https://static.rust-lang.org/rustup/archive/$rustup_version/$host/rustup-init"
echo "$rustup_sha256  $download/rustup-init" | "${sha256_check[@]}"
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
