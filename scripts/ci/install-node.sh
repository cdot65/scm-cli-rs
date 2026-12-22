#!/usr/bin/env bash
# Installs checksum-pinned Node.js and pnpm for this job only, ignoring any that the runner image
# already has. Later steps find them through GITHUB_PATH. The pnpm version must match
# "packageManager" in docs-site/package.json.
# Node.js needs the system package libatomic1.
# Usage: install-node.sh
set -euo pipefail

node_version=26.15.1
node_sha256=1866b4e5a0116e006cdffd40c32980429760613406df18fa5e8900efd0a662cd
pnpm_version=12.24.0
pnpm_sha256=1c67021e5203fb4c9cf11d9a4ade225417b299e6ef0316203e15b85cbe374585

if [ "$(uname -m)" != x86_64 ]; then
    echo "this script pins the x86_64 builds only; the machine is $(uname -m)" >&2
    exit 1
fi

download=$(mktemp -d)
trap 'rm -rf "$download"' EXIT

# fetch <url> <sha256> <file>
fetch() {
    curl --proto '=https' --tlsv1.2 --retry 3 -fsSL -o "$3" "$1"
    echo "$2  $3" | sha256sum --check --strict
}

fetch "https://nodejs.org/dist/v$node_version/node-v$node_version-linux-x64.tar.gz" \
    "$node_sha256" "$download/node.tar.gz"
fetch "https://github.com/pnpm/pnpm/releases/download/v$pnpm_version/pnpm-linux-x64.tar.gz" \
    "$pnpm_sha256" "$download/pnpm.tar.gz"

node_home="$RUNNER_TEMP/node"
pnpm_home="$RUNNER_TEMP/pnpm"
mkdir -p "$node_home" "$pnpm_home"
tar -xzf "$download/node.tar.gz" -C "$node_home" --strip-components=1
tar -xzf "$download/pnpm.tar.gz" -C "$pnpm_home"

export PATH="$pnpm_home:$node_home/bin:$PATH"
node --version
pnpm --version

# The last line written ends up first in PATH.
echo "$node_home/bin" >> "$GITHUB_PATH"
echo "$pnpm_home" >> "$GITHUB_PATH"
