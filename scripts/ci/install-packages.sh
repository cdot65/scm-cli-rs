#!/usr/bin/env bash
# Installs Debian or Ubuntu packages, whether the job runs as root or as a user with sudo.
# Usage: install-packages.sh <package>...
set -euo pipefail

as_root=()
if [ "$(id -u)" -ne 0 ]; then
    as_root=(sudo)
fi

"${as_root[@]}" apt-get update -qq
"${as_root[@]}" env DEBIAN_FRONTEND=noninteractive \
    apt-get install -y -qq --no-install-recommends "$@"
