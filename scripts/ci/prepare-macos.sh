#!/usr/bin/env bash
# Keeps a job on the Mac build host from leaving files behind. Folders persist there, and the runner
# deletes a job's own folder only when the job ends in an orderly way.
# Usage: prepare-macos.sh
set -euo pipefail

# Temporary files go into the job's folder, so they are deleted with it.
echo "TMPDIR=$RUNNER_TEMP" >> "$GITHUB_ENV"

# The runner gives each job a folder with a random name that holds "tmp" and "hostexecutor". After a
# crash or a power cut it stays. No job runs for a day, so an older one belongs to none.
jobs=$(dirname "$(dirname "$RUNNER_TEMP")")
find "$jobs" -mindepth 2 -maxdepth 2 -type d -name hostexecutor -mtime +1 |
    while IFS= read -r left; do
        echo "removing $(dirname "$left"), which an interrupted job left"
        rm -rf "$(dirname "$left")"
    done
