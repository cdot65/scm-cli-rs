#!/usr/bin/env bash
# Makes an Apple Silicon Mac a CI build host for this repository only. Run it on the Mac:
#
#   sudo bash setup-macos-runner.sh               install or update; asks for the runner's UUID and token
#   sudo bash setup-macos-runner.sh --register    the same, replacing the stored UUID and token
#   sudo bash setup-macos-runner.sh --register <file>
#                                                 the same, from a file with the UUID and the token on a
#                                                 line each, which it deletes when the runner has them
#   sudo bash setup-macos-runner.sh --uninstall   remove everything it made
#
# Jobs run directly on the Mac, with no container around them. So they run as the user "scm-ci", which
# is not an administrator, has no password and cannot read other people's home folders. A job can read
# the runner's own token, so the runner must be registered for this repository only. Never put signing
# keys, tenant credentials or other secrets where scm-ci can read them.
#
# It works with the bash 3.2 that macOS has.
set -euo pipefail

instance=https://git.cdot.io/
repository=cdot.io/scm-cli-rs
label=macos-arm64

runner_version=13.3.0
# The build of the Homebrew bottle: Forgejo publishes none for macOS. Homebrew itself is not needed.
runner_sha256=b1441e9c38cbc1218324ca35bcb89302cf05ced203898c86cb2453ea78bf6032
# GitHub-style actions, such as the checkout, need Node.js. Same version as install-node.sh.
node_version=26.15.1
node_sha256=61736b6519adcc3142aba5a7cffe0763cd750f96b58a27ea4c95f109d9fe6515

user=scm-ci
home=/Users/$user
prefix=/opt/scm-ci-runner
config=$prefix/config.yaml
service=io.cdot.scm-ci-runner
plist=/Library/LaunchDaemons/$service.plist
log=/Library/Logs/$service.log
crontabs=/private/var/at/tabs
shared_folders="/private/tmp /private/var/tmp /private/var/folders /private/var/at/jobs /Users/Shared"

say() { printf '==> %s\n' "$*"; }
fail() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

stop_service() {
    launchctl print "system/$service" >/dev/null 2>&1 || return 0
    say "Stopping the runner (a running job gets up to five minutes)"
    launchctl bootout "system/$service" || true
    local waited=0
    while launchctl print "system/$service" >/dev/null 2>&1; do
        [ "$waited" -lt 330 ] || fail "the runner did not stop"
        sleep 1
        waited=$((waited + 1))
    done
}

# The process IDs of everything that runs as the user ID $1 or was started by it.
processes_of() {
    ps -A -o uid= -o ruid= -o pid= -o state= |
        awk -v id="$1" '($1 == id || $2 == id) && $4 !~ /^Z/ {print $3}'
}

# A process that a job detached outlives the job and the service, and could go on as the next user with
# the same ID. Whatever could start another one goes too. Call it while the service is stopped.
end_processes() {
    local id running tries=0
    id=$(id -u "$user" 2>/dev/null) || return 0
    [ "$id" -ge 500 ] || fail "$user has the ID $id, which belongs to the system"
    say "Ending what still runs as $user"
    while :; do
        if [ -e "$crontabs/$user" ]; then crontab -u "$user" -r || true; fi
        launchctl bootout "user/$id" >/dev/null 2>&1 || true
        running=$(processes_of "$id")
        if [ -z "$running" ] && [ ! -e "$crontabs/$user" ]; then return; fi
        [ "$tries" -lt 30 ] || fail "cannot end every process and crontab of $user; restart the Mac and run this again"
        # shellcheck disable=SC2086 # One argument for each process. One may have ended by itself.
        [ -z "$running" ] || kill -KILL $running 2>/dev/null || true
        sleep 1
        tries=$((tries + 1))
    done
}

# Removes what the user left in the folders that everyone may write to.
remove_shared_files() {
    local id folder left
    id=$(id -u "$user" 2>/dev/null) || return 0
    for folder in $shared_folders; do
        [ -d "$folder" ] || continue
        find -x "$folder" -user "$id" -delete || true
        left=$(find -x "$folder" -user "$id" 2>/dev/null || true)
        [ -z "$left" ] || printf 'Remove this yourself, it belonged to %s:\n%s\n' "$user" "$left" >&2
    done
}

uninstall() {
    local answer
    printf 'This removes the user %s with %s, %s and the runner service. Continue? [y/N] ' "$user" "$home" "$prefix"
    read -r answer </dev/tty
    [ "$answer" = y ] || fail "nothing was removed"
    stop_service
    end_processes
    rm -f "$plist" "$log"
    rm -rf /opt/scm-ci-runner /Users/scm-ci
    remove_shared_files
    if dscl . -read "/Users/$user" >/dev/null 2>&1; then dscl . -delete "/Users/$user"; fi
    if dscl . -read "/Groups/$user" >/dev/null 2>&1; then dscl . -delete "/Groups/$user"; fi
    say "Removed. Also delete the runner at $instance$repository/settings/actions/runners"
}

check_mac() {
    [ "$(uname -s)" = Darwin ] || fail "this script is for macOS"
    [ "$(id -u)" = 0 ] || fail "run it with sudo"
    [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] || fail "this Mac is not Apple Silicon"
}

check_tools() {
    [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 15 ] || fail "macOS 15 or newer is needed"
    xcrun --find clang >/dev/null 2>&1 ||
        fail "the command line tools are missing: run 'xcode-select --install', wait for it to finish, then run this again"
}

create_user() {
    if dscl . -read "/Users/$user" >/dev/null 2>&1; then
        [ "$(dscl . -read "/Users/$user" NFSHomeDirectory | awk '{print $2}')" = "$home" ] ||
            fail "a user named $user exists that this script did not make"
        end_processes
    else
        if [ -e "$home" ] || [ -L "$home" ]; then fail "$home exists without its user; remove it first"; fi
        say "Creating the user $user"
        local id=600
        local taken
        taken=$(dscl . -list /Users UniqueID && dscl . -list /Groups PrimaryGroupID)
        taken=" $(printf '%s\n' "$taken" | awk '{print $NF}' | tr '\n' ' ') "
        while [[ $taken == *" $id "* ]]; do id=$((id + 1)); done
        # A group of its own: members of "staff" can open other people's home folders.
        dscl . -create "/Groups/$user"
        dscl . -create "/Groups/$user" PrimaryGroupID "$id"
        dscl . -create "/Groups/$user" Password '*'
        dscl . -create "/Users/$user"
        dscl . -create "/Users/$user" UniqueID "$id"
        dscl . -create "/Users/$user" PrimaryGroupID "$id"
        dscl . -create "/Users/$user" RealName "scm-cli-rs CI"
        dscl . -create "/Users/$user" UserShell /bin/bash
        dscl . -create "/Users/$user" Password '*'
        dscl . -create "/Users/$user" IsHidden 1
        dscl . -create "/Users/$user" NFSHomeDirectory "$home"
    fi
    dscacheutil -flushcache
}

as_user() { (cd / && sudo -n -u "$user" "$@"); }

create_folders() {
    # Only root can replace $home, because /Users belongs to root. Jobs can put a link in the place of
    # anything inside it, so root must never change an owner or a mode there.
    [ ! -L "$home" ] || fail "$home is a symbolic link"
    [ -d "$home" ] || mkdir -m 700 "$home"
    chown "$user:$user" "$home"
    chmod 700 "$home"
    local folder
    for folder in "$home/work" "$home/tmp"; do
        [ ! -L "$folder" ] || fail "$folder is a symbolic link, which only a job can have made; run this with --uninstall and set it up again"
        as_user /bin/mkdir -p "$folder"
        as_user /bin/chmod 700 "$folder"
    done
}

check_isolation() {
    say "Checking what $user can reach"
    if dseditgroup -o checkmember -m "$user" admin >/dev/null 2>&1; then
        fail "$user is an administrator; remove it from the group admin"
    fi
    as_user /usr/bin/true || fail "cannot run a command as $user"
    local other open=
    for other in /Users/*; do
        case "$other" in "$home" | /Users/Shared) continue ;; esac
        [ -d "$other" ] || continue
        if as_user /bin/ls "$other" >/dev/null 2>&1; then
            printf 'CI jobs could read %s. Close it with: sudo chmod go-rx "%s"\n' "$other" "$other" >&2
            open=yes
        fi
    done
    [ -z "$open" ] || fail "close the folders above, then run this again (the runner is not running)"
}

# fetch <url> <sha256> <file> [header]
fetch() {
    curl --proto '=https' --tlsv1.2 --retry 3 -fsSL ${4:+-H "$4"} -o "$3" "$1"
    printf '%s  %s\n' "$2" "$3" | shasum -a 256 -c - >/dev/null || fail "wrong checksum: $1"
}

install_programs() {
    say "Installing forgejo-runner $runner_version and Node.js $node_version in $prefix"
    # The public registry wants a token, but any value will do.
    fetch "https://ghcr.io/v2/homebrew/core/forgejo-runner/blobs/sha256:$runner_sha256" \
        "$runner_sha256" "$download/runner.tar.gz" "Authorization: Bearer QQ=="
    fetch "https://nodejs.org/dist/v$node_version/node-v$node_version-darwin-arm64.tar.gz" \
        "$node_sha256" "$download/node.tar.gz"
    mkdir -p "$download/runner" "$download/node"
    tar -xzf "$download/runner.tar.gz" -C "$download/runner"
    tar -xzf "$download/node.tar.gz" -C "$download/node" --strip-components=1

    install -d -o root -g wheel -m 755 "$prefix" "$prefix/bin"
    install -o root -g wheel -m 755 \
        "$download/runner/forgejo-runner/$runner_version/bin/forgejo-runner" "$prefix/bin/forgejo-runner"
    rm -rf /opt/scm-ci-runner/node
    mv "$download/node" "$prefix/node"
    chown -R root:wheel "$prefix/node"
    chmod -R a+rX,go-w "$prefix/node"
    "$prefix/bin/forgejo-runner" --version
    "$prefix/node/bin/node" --version
}

# Sets uuid and token of its caller.
ask_registration() {
    cat <<TEXT

Create the runner in Forgejo:
  1. Open $instance$repository/settings/actions/runners
     (the page of this repository, not of the organisation or your account)
  2. Choose "Create new runner" and name it: jadzia
  3. Copy the UUID and the token it shows.

TEXT
    read -r -p "UUID: " uuid </dev/tty
    read -r -s -p "Token (not shown): " token </dev/tty
    printf '\n'
}

write_config() {
    if [ -f "$config" ] && [ "$register" = no ]; then
        say "Keeping the stored registration"
        return
    fi
    local uuid token
    if [ -n "$registration" ]; then
        { read -r uuid && read -r token; } <"$registration" || fail "$registration needs two lines"
    else
        ask_registration
    fi
    [[ $uuid =~ ^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$ ]] || fail "that is not a UUID"
    [[ $token =~ ^[A-Za-z0-9_-]{20,}$ ]] || fail "that does not look like a runner token"

    # The folder belongs to root, so a job can read this file but not change it.
    rm -f "$config"
    install -o root -g "$user" -m 640 /dev/null "$config"
    cat >"$config" <<YAML
log:
  level: info
runner:
  capacity: 1
  timeout: 1h
  shutdown_timeout: 5m
  labels:
    - "$label:host"
cache:
  enabled: false
host:
  workdir_parent: $home/work
server:
  connections:
    forgejo:
      url: $instance
      uuid: $uuid
      token: $token
YAML
    if [ -n "$registration" ]; then rm -f "$registration"; fi
}

start_service() {
    say "Starting the runner; it also starts when the Mac does"
    : >"$log"
    chown "$user:$user" "$log"
    chmod 640 "$log"
    cat >"$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$service</string>
  <key>ProgramArguments</key>
  <array>
    <string>$prefix/bin/forgejo-runner</string>
    <string>daemon</string>
    <string>--config</string>
    <string>$config</string>
  </array>
  <key>UserName</key><string>$user</string>
  <key>GroupName</key><string>$user</string>
  <key>WorkingDirectory</key><string>$home</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>$home</string>
    <key>TMPDIR</key><string>$home/tmp</string>
    <key>PATH</key><string>$prefix/node/bin:/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>30</integer>
  <key>ExitTimeOut</key><integer>320</integer>
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardOutPath</key><string>$log</string>
  <key>StandardErrorPath</key><string>$log</string>
</dict>
</plist>
PLIST
    chown root:wheel "$plist"
    chmod 644 "$plist"
    plutil -lint "$plist" >/dev/null || fail "the service file is not valid"
    launchctl bootstrap system "$plist"

    sleep 10
    local first second
    first=$(launchctl print "system/$service" | awk '$1 == "pid" {print $3}' || true)
    sleep 5
    second=$(launchctl print "system/$service" | awk '$1 == "pid" {print $3}' || true)
    say "Last lines of $log"
    tail -n 8 "$log"
    if [ -z "$first" ] || [ "$first" != "$second" ]; then
        fail "the runner does not stay up; see the lines above. A wrong token? Run this again with --register"
    fi
}

main() {
    register=no
    registration=
    case "${1:-}" in
        "") ;;
        --register)
            register=yes
            registration=${2:-}
            [ -z "$registration" ] || [ -f "$registration" ] || fail "there is no file $registration"
            ;;
        --uninstall) ;;
        *) fail "usage: setup-macos-runner.sh [--register [<file>] | --uninstall]" ;;
    esac
    check_mac
    if [ "${1:-}" = --uninstall ]; then
        uninstall
        return
    fi
    check_tools
    download=$(mktemp -d)
    trap 'rm -rf "$download"' EXIT
    stop_service
    create_user
    create_folders
    check_isolation
    install_programs
    write_config
    start_service
    say "Done. The runner page should now show the runner as idle, with the label $label"
    if pmset -g | awk '$1 == "sleep" && $2 != 0 {found = 1} END {exit !found}'; then
        say "This Mac goes to sleep when idle, and jobs wait while it does. To keep it awake on power: sudo pmset -c sleep 0"
    fi
}

# Everything is read before anything runs.
main "$@"
exit
