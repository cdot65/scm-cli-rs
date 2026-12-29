#!/usr/bin/env bash
# Makes a release: checks, builds, signs, packs, and publishes on Forgejo. docs/RELEASING.md says
# what it needs and what to do when it stops.
# Usage: release.sh <version> [--dry-run] [--linux-only]
#        release.sh <version> --github [--dry-run]
#   --dry-run     check, build and pack, and only print what would sign, upload, tag or publish
#   --linux-only  leave macOS out, and the only way to run this on Linux
#   --github      build nothing, and put the files of the release on Forgejo on GitHub too
#
# It has to work with the bash 3.2 of macOS.
set -Eeuo pipefail

repository=cdot.io/scm-cli-rs
website=https://git.cdot.io/$repository
mirror=cdot65/scm-cli-rs
mirror_website=https://github.com/$mirror
identifier=io.cdot.scm
ci_jobs="linux musl docs macos"
documents="README.md LICENSE NOTICE THIRD-PARTY-LICENSES.txt"
mac_target=aarch64-apple-darwin
linux_targets="x86_64-unknown-linux-musl aarch64-unknown-linux-musl"

version=
dry_run=no
linux_only=no
github=no
problems=0
step=arguments
finished=no
# What this run left on Forgejo, or on GitHub with --github, and in git: no, maybe or yes.
draft=no
draft_id=
tag_here=no
tag_pushed=no
published=no

say() {
    printf '%s\n' "$*"
}

begin() {
    step=$1
    printf '\n== %s\n' "$1"
}

fail() {
    printf 'release: %s\n' "$*" >&2
    exit 1
}

usage() {
    printf 'release: %s\nusage: release.sh <version> [--dry-run] [--linux-only | --github]\n' "$1" >&2
    finished=yes
    exit 2
}

# Ends a real run. A dry run goes on, to find what else is wrong, and fails at the end.
problem() {
    [ "$dry_run" = yes ] || fail "$@"
    problems=$((problems + 1))
    printf 'release: PROBLEM: %s\n' "$*" >&2
}

# Runs a command that signs, uploads, tags or publishes. A dry run only prints it.
change() {
    if [ "$dry_run" = yes ]; then
        printf 'dry run, not done: %s\n' "$*"
    else
        "$@"
    fi
}

# Says at the end of a run that failed what is left, and how to go on.
# shellcheck disable=SC2329 # The trap calls it.
at_exit() {
    code=$?
    trap - EXIT
    if [ "$code" -ne 0 ] && [ "$finished" = no ]; then
        {
            printf '\nrelease: stopped (exit %s) in the step: %s\n' "$code" "$step"
            if [ "$github" = yes ]; then
                if [ "$published" != no ]; then
                    say "release: v$version may be public on GitHub already. Look at $mirror_website/releases before doing anything else."
                elif [ "$draft" != no ]; then
                    say "release: a draft release for v$version may be left on GitHub. Nobody without write access sees it."
                    say "release: delete it (docs/RELEASING.md, \"A draft is left on GitHub\") and run this again."
                else
                    say "release: nothing was put on GitHub. Correct the cause and run this again."
                fi
            elif [ "$published" != no ]; then
                say "release: v$version may be public already. Look at $website/releases before doing anything else."
            elif [ "$tag_pushed" = yes ]; then
                say "release: the tag v$version is on origin, and the release $draft_id has all files. It may be public already."
                say "release: do not run this again for $version. Go on with docs/RELEASING.md, \"The tag is pushed\"."
            elif [ "$tag_pushed" = maybe ]; then
                say "release: it is not known whether the tag v$version is on origin. If it is, the release $draft_id may be public already."
                say "release: look with: git ls-remote origin refs/tags/v$version. Then see docs/RELEASING.md, \"When it stops\"."
            elif [ "$draft" != no ]; then
                if [ "$draft" = maybe ]; then
                    say "release: a draft release for v$version may be left. Look at $website/releases"
                else
                    say "release: the draft release $draft_id for v$version is left. Nobody without write access sees it."
                fi
                say "release: no tag is on origin. Delete the draft (docs/RELEASING.md, \"A draft is left\") and run this again."
            else
                say "release: nothing was uploaded, tagged or published. Correct the cause and run this again."
            fi
            [ "$tag_here" = no ] || [ "$tag_pushed" = yes ] ||
                say "release: a tag v$version is left in this checkout. If it is not on origin: git tag -d v$version"
        } >&2
    fi
    exit "$code"
}

read_arguments() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --dry-run) dry_run=yes ;;
            --linux-only) linux_only=yes ;;
            --github) github=yes ;;
            -*) usage "unknown flag $1" ;;
            *)
                [ -z "$version" ] || usage "more than one version"
                version=$1
                ;;
        esac
        shift
    done
    [ -n "$version" ] || usage "no version"
    grep -E -q '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$' <<< "$version" ||
        usage "'$version' is not a version such as 0.1.0, without a v"
    [ "$github" = no ] || [ "$linux_only" = no ] ||
        usage "--github takes the files that the release on Forgejo has, so --linux-only does not fit"
}

need_commands() {
    missing=
    for tool in "$@"; do
        command -v "$tool" > /dev/null || missing="$missing $tool"
    done
    [ -z "$missing" ] || fail "these tools are missing:$missing"
    if command -v sha256sum > /dev/null; then
        checksum="sha256sum"
    elif command -v shasum > /dev/null; then
        checksum="shasum -a 256"
    else
        fail "neither sha256sum nor shasum is there"
    fi
}

check_tools() {
    begin "tools"
    host="$(uname -s) $(uname -m)"
    case "$host" in
        "Darwin arm64") ;;
        "Linux x86_64")
            [ "$linux_only" = yes ] || fail "on Linux only --linux-only works: macOS programs are signed on a Mac"
            ;;
        *) fail "this runs on Apple Silicon macOS and on Linux x86_64, not on $host" ;;
    esac
    targets=$linux_targets
    needed="git cargo rustc rustup cargo-zigbuild zig tea jq tar gzip od cmp awk"
    if [ "$linux_only" = no ]; then
        targets="$linux_targets $mac_target"
        needed="$needed security codesign xcrun ditto lipo otool"
    fi
    # shellcheck disable=SC2086 # Each word is a tool.
    need_commands $needed

    # The CI workflow is the one place that says which Rust version builds scm.
    rust_version=$(sed -n 's/^  RUST_VERSION: "\([0-9.]*\)"$/\1/p' .forgejo/workflows/ci.yml)
    [ -n "$rust_version" ] || fail "cannot read RUST_VERSION in .forgejo/workflows/ci.yml"
    export RUSTUP_TOOLCHAIN=$rust_version
    installed=$(rustup target list --installed) ||
        fail "Rust $rust_version is missing: rustup toolchain install $rust_version"
    for target in $targets; do
        grep -x -q "$target" <<< "$installed" ||
            fail "the target is missing: rustup target add --toolchain $rust_version $target"
    done
    actual=$(rustc --version | awk '{ print $2 }')
    [ "$actual" = "$rust_version" ] ||
        fail "rustc is $actual, not $rust_version as in CI. The rustc and cargo of rustup have to come first in PATH"
    say "$host, Rust $rust_version, $(cargo-zigbuild --version), zig $(zig version)"
}

# Makes a request with the login of tea. Leaves the HTTP status in $status and the answer in
# $work/answer. tea itself succeeds with an HTTP error too.
api() {
    method=$1
    path=$2
    body=${3:-}
    status=
    set -- -i -X "$method"
    [ -z "$login" ] || set -- "$@" --login "$login"
    [ -z "$body" ] || set -- "$@" -d "@$body"
    if ! tea api "$@" "$path" > "$work/answer" 2> "$work/headers" < /dev/null; then
        cat "$work/headers" >&2
        fail "tea cannot reach Forgejo with $method $path"
    fi
    status=$(sed -n 's|^HTTP/[0-9.]* \([0-9][0-9][0-9]\).*|\1|p' "$work/headers" | tail -n 1)
}

message() {
    jq -r '.message? // empty' "$work/answer" 2> /dev/null | head -n 1
}

# Leaves the state, draft or published, and the ID of each release for the tag in $releases.
find_releases() {
    releases=
    page=1
    while :; do
        api GET "repos/$repository/releases?limit=50&page=$page"
        [ "$status" = 200 ] || fail "cannot list the releases: HTTP $status $(message)"
        jq -e 'type == "array"' "$work/answer" > /dev/null || fail "the list of releases is not a list"
        [ "$(jq length "$work/answer")" -gt 0 ] || return 0
        releases="$releases$(jq -r --arg tag "$tag" \
            '.[] | select(.tag_name == $tag) | (if .draft then "draft" else "published" end) + " \(.id) "' \
            "$work/answer")"
        page=$((page + 1))
        [ "$page" -le 200 ] || fail "the list of releases does not end"
    done
}

check_ci() {
    api GET "repos/$repository/commits/$commit/status?limit=100"
    if [ "$status" != 200 ]; then
        problem "cannot read what CI says about $commit: HTTP $status $(message)"
        return
    fi
    for job in $ci_jobs; do
        # The run for the push to main. That of the pull request may have used a cache.
        result=$(jq -r --arg context "CI / $job (push)" \
            '[.statuses[]? | select(.context == $context)] | sort_by(.id) | last | .status // "missing"' \
            "$work/answer")
        [ "$result" = success ] ||
            problem "the CI job $job is '$result' for the push of $commit, not 'success'"
    done
}

write_notes() {
    [ -f CHANGELOG.md ] || {
        problem "CHANGELOG.md is missing, and it has the release notes"
        return
    }
    awk -v version="$version" '
        /^```/ { code = !code }
        !code && /^## / {
            if (found) exit
            if ($2 == version) { found = 1; next }
        }
        found { print }
    ' CHANGELOG.md > "$work/notes.md"
    grep -q '[^[:space:]]' "$work/notes.md" ||
        problem "CHANGELOG.md has no section '## $version', or it is empty"
}

check_checkout() {
    commit=$(git rev-parse HEAD)
    say "commit $commit"

    branch=$(git symbolic-ref --quiet --short HEAD || echo "no branch")
    [ "$branch" = main ] || problem "this is $branch, not main"
    changes=$(git status --porcelain)
    [ -z "$changes" ] || problem "the checkout is not clean:
$changes"
    origin=$(git config --get remote.origin.url || true)
    case "$origin" in
        */"$repository" | */"$repository.git" | *:"$repository" | *:"$repository.git") ;;
        *) problem "origin is not $repository" ;;
    esac
    remote_main=$(git ls-remote origin refs/heads/main | awk '{ print $1 }') || fail "cannot reach origin"
    [ "$remote_main" = "$commit" ] ||
        problem "HEAD is not main of origin, which is ${remote_main:-missing}"
}

check_repository() {
    begin "state of the repository"
    for document in $documents; do
        [ -s "$document" ] || fail "$document is missing. Every archive needs it"
    done
    check_checkout
    crate_version=$(awk -F '"' '
        /^\[/ { inside = ($0 == "[workspace.package]") }
        inside && /^version *=/ { print $2 }
    ' Cargo.toml)
    [ -n "$crate_version" ] || fail "cannot read the version in Cargo.toml"
    [ "$crate_version" = "$version" ] || problem "Cargo.toml has the version $crate_version, not $version"
    if git rev-parse --quiet --verify "refs/tags/$tag" > /dev/null; then
        problem "the tag $tag exists in this checkout"
    fi
    remote_tag=$(git ls-remote origin "refs/tags/$tag") || fail "cannot reach origin"
    [ -z "$remote_tag" ] || problem "the tag $tag exists on origin"
    write_notes

    api GET "repos/$repository"
    [ "$status" = 200 ] || fail "cannot read $repository on Forgejo: HTTP $status $(message)"
    [ "$(jq -r .html_url "$work/answer")" = "$website" ] || fail "the login of tea is not for $website"
    [ "$(jq -r .permissions.push "$work/answer")" = true ] ||
        problem "the login of tea cannot write to $repository"
    find_releases
    [ -z "$releases" ] || problem "Forgejo has a release for $tag: $releases"
    check_ci

    if [ "$linux_only" = no ]; then
        if [ -z "$sign_identity" ]; then
            problem "SCM_RELEASE_SIGN_IDENTITY is not set. Without a certificate, release with --linux-only"
        elif ! grep -F -q -- "$sign_identity" <<< "$(security find-identity -v -p codesigning)"; then
            problem "the keychain has no valid certificate for SCM_RELEASE_SIGN_IDENTITY"
        fi
        if [ -z "$notary_profile" ]; then
            problem "SCM_RELEASE_NOTARY_PROFILE is not set. Without it, release with --linux-only"
        elif ! xcrun notarytool history --keychain-profile "$notary_profile" > /dev/null 2>&1; then
            problem "notarytool cannot sign in with SCM_RELEASE_NOTARY_PROFILE"
        fi
    fi
}

# Stops if the program has a path of the machine that built it.
check_local_paths() {
    for local_path in "$HOME" "$cargo_home" "$rustup_home" "$root" "/$(id -un)/"; do
        [ "${#local_path}" -gt 2 ] || continue
        if grep -a -F -q -- "$local_path" "$1"; then
            fail "$1 has a local path in it: $local_path"
        fi
    done
}

build() {
    begin "build"
    cargo_home=${CARGO_HOME:-$HOME/.cargo}
    rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
    case "$root$cargo_home$rustup_home" in
        *[[:space:]]*) fail "the checkout, CARGO_HOME and RUSTUP_HOME must have no space in their paths" ;;
    esac

    # Nothing of the maintainer's own settings may change what is built.
    unset RUSTFLAGS RUSTC RUSTC_WORKSPACE_WRAPPER CARGO_BUILD_TARGET CFLAGS CPPFLAGS TARGET_CFLAGS
    for name in $(compgen -e | grep -E '^CARGO_(PROFILE|TARGET)_' || true); do
        unset "$name"
    done
    export RUSTC_WRAPPER=
    export CARGO_INCREMENTAL=0
    export CARGO_TARGET_DIR=$work/build

    separator=$(printf '\037')
    rust_flags=
    c_flags=
    for map in "$rustup_home=/rustup" "$cargo_home=/cargo" "$root=/scm-cli"; do
        rust_flags="$rust_flags${rust_flags:+$separator}--remap-path-prefix=$map"
        c_flags="$c_flags${c_flags:+ }-ffile-prefix-map=$map"
    done
    export CARGO_ENCODED_RUSTFLAGS=$rust_flags

    for target in $targets; do
        say "building $target"
        export "CFLAGS_$(printf '%s' "$target" | tr - _)=$c_flags"
        if [ "$target" = "$mac_target" ]; then
            cargo build --release --locked --package scm-cli --target "$target"
        else
            cargo zigbuild --release --locked --package scm-cli --target "$target"
        fi
        check_program "$target" "$(program_of "$target")"
    done
}

program_of() {
    printf '%s\n' "$work/build/$1/release/scm"
}

check_program() {
    if [ "$1" = "$mac_target" ]; then
        scripts/ci/check-macos-binary.sh "$2"
    else
        scripts/ci/check-static-binary.sh "$2" "$1"
    fi
    check_local_paths "$2"
}

# The linker of macOS signs ad hoc, and codesign --verify takes that for good. So this looks who
# signed it.
check_signature() {
    codesign --verify --strict "$1" || fail "the signature of $1 is not valid"
    signature=$(codesign --display --verbose=4 "$1" 2>&1) || fail "cannot read the signature of $1"
    grep -q '^Authority=Developer ID Application: ' <<< "$signature" ||
        fail "$1 is not signed with a Developer ID certificate"
    grep -E -q '^CodeDirectory .*flags=0x[0-9a-f]+\(([a-z,-]+,)?runtime[,)]' <<< "$signature" ||
        fail "$1 is signed without the hardened runtime"
    grep -q '^Timestamp=' <<< "$signature" || fail "$1 is signed without a secure time stamp"
    grep -x -q "Identifier=$identifier" <<< "$signature" ||
        fail "$1 is not signed with the identifier $identifier"
}

notarise() {
    ditto -c -k --keepParent "$1" "$work/scm.zip"
    code=0
    xcrun notarytool submit "$work/scm.zip" --keychain-profile "$notary_profile" --wait \
        --output-format json > "$work/notary.json" || code=$?
    result=$(jq -r '.status // empty' "$work/notary.json" 2> /dev/null || true)
    submission=$(jq -r '.id // empty' "$work/notary.json" 2> /dev/null || true)
    if [ "$code" -ne 0 ] || [ "$result" != Accepted ]; then
        cat "$work/notary.json" >&2
        if [ -n "$submission" ]; then
            xcrun notarytool log "$submission" --keychain-profile "$notary_profile" >&2 || true
        fi
        fail "Apple did not accept the program: the status is '${result:-unknown}', submission ${submission:-unknown}"
    fi
    say "notarised: submission $submission is Accepted"
}

sign() {
    [ "$linux_only" = no ] || return 0
    begin "sign and notarise macOS"
    program=$(program_of "$mac_target")
    if [ "$dry_run" = yes ]; then
        say "dry run, not done: codesign with SCM_RELEASE_SIGN_IDENTITY, the hardened runtime and a time stamp"
        say "dry run, not done: notarytool submit with SCM_RELEASE_NOTARY_PROFILE"
        say "The macOS archive of this dry run is NOT signed. Give it to nobody."
        return
    fi
    codesign --force --options runtime --timestamp --identifier "$identifier" \
        --sign "$sign_identity" "$program"
    check_signature "$program"
    notarise "$program"
}

# Writes an archive to standard output. The same files give the same bytes: the order, the owner, the
# modes and the times are fixed, and ustar has no place for the metadata of macOS.
archive() {
    set -- "$1"
    for document in $documents scm; do
        set -- "$@" "$1/$document"
    done
    if [[ "$(tar --version)" == *"GNU tar"* ]]; then
        tar --format=ustar --no-recursion --numeric-owner --owner=0 --group=0 -C "$work/stage" -cf - "$@"
    else
        tar --format=ustar --no-recursion --uid 0 --gid 0 --uname '' --gname '' -C "$work/stage" -cf - "$@"
    fi | gzip -n -9
}

pack() {
    begin "pack"
    export COPYFILE_DISABLE=1
    commit_time=$(TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M.%S)
    mkdir "$work/stage"
    for target in $targets; do
        name=scm-cli-$version-$target
        if [ "$target" = "$mac_target" ] && [ "$dry_run" = no ]; then
            check_signature "$(program_of "$target")"
        fi
        mkdir "$work/stage/$name"
        cp "$(program_of "$target")" "$work/stage/$name/scm"
        for document in $documents; do
            cp "$document" "$work/stage/$name/$document"
            chmod 644 "$work/stage/$name/$document"
        done
        chmod 755 "$work/stage/$name" "$work/stage/$name/scm"
        TZ=UTC touch -t "$commit_time" "$work/stage/$name"/* "$work/stage/$name"
        archive "$name" > "$dist/$name.tar.gz"
    done
    (cd "$dist" && $checksum scm-cli-*.tar.gz > SHA256SUMS)
}

verify() {
    begin "verify the archives"
    (cd "$dist" && $checksum -c SHA256SUMS)
    mkdir "$work/unpacked"
    for target in $targets; do
        name=scm-cli-$version-$target
        expected="$name/"
        for document in $documents scm; do
            expected="$expected
$name/$document"
        done
        [ "$(tar -tzf "$dist/$name.tar.gz")" = "$expected" ] || fail "$name.tar.gz has other files in it than expected"
        if tar --numeric-owner -tvzf "$dist/$name.tar.gz" |
            grep -v -E '^(drwxr-xr-x|-rwxr-xr-x|-rw-r--r--) +(0/0|0 +0 +0) '; then
            fail "$name.tar.gz has a wrong mode or owner"
        fi
        tar -xzf "$dist/$name.tar.gz" -C "$work/unpacked"
        for document in $documents; do
            cmp "$document" "$work/unpacked/$name/$document"
        done
        program=$work/unpacked/$name/scm
        cmp "$(program_of "$target")" "$program"
        [ -x "$program" ] || fail "scm in $name.tar.gz is not executable"
        check_program "$target" "$program"
        if [ "$target" = "$mac_target" ] && [ "$dry_run" = no ]; then
            check_signature "$program"
        fi
    done
}

# Succeeds if the draft has the file with its full size.
is_uploaded() {
    size=$(($(wc -c < "$1")))
    api GET "repos/$repository/releases/$draft_id/assets"
    [ "$status" = 200 ] || fail "cannot list the files of the draft: HTTP $status $(message)"
    there=$(jq -r --arg name "${1##*/}" '.[] | select(.name == $name) | .size' "$work/answer")
    [ -n "$there" ] || return 1
    [ "$there" = "$size" ] || fail "${1##*/} is on the draft with $there bytes and not $size"
}

upload() {
    for attempt in 1 2 3; do
        set -- "$1"
        [ -z "$login" ] || set -- "$1" --login "$login"
        file=$1
        shift
        # Without --repo, tea looks for a login with the SSH host of origin, which is not the host of
        # the website. Without HTTP/2, because large uploads to this Forgejo have stalled with it.
        GODEBUG=http2client=0 tea releases assets create --repo "$repository" ${1+"$@"} "$tag" "$file" < /dev/null ||
            say "attempt $attempt to upload ${file##*/} failed" >&2
        set -- "$file"
        if is_uploaded "$file"; then
            say "uploaded ${file##*/}"
            return
        fi
    done
    fail "cannot upload ${file##*/}"
}

make_draft() {
    begin "draft release"
    if [ "$dry_run" = yes ]; then
        say "dry run, not done: make a draft release for $tag and upload to it:"
        (cd "$dist" && ls -l SHA256SUMS scm-cli-*.tar.gz)
        return
    fi
    [ "$(git rev-parse HEAD)" = "$commit" ] && [ -z "$(git status --porcelain)" ] ||
        fail "the checkout has changed since the build"
    find_releases
    [ -z "$releases" ] || fail "Forgejo has a release for $tag by now: $releases"
    prerelease=false
    case "$version" in *-*) prerelease=true ;; esac
    jq -n --arg tag "$tag" --arg commit "$commit" --arg name "scm-cli $version" \
        --rawfile body "$work/notes.md" --argjson prerelease "$prerelease" \
        '{tag_name: $tag, target_commitish: $commit, name: $name, body: $body, draft: true, prerelease: $prerelease}' \
        > "$work/draft.json"
    draft=maybe
    api POST "repos/$repository/releases" "$work/draft.json"
    case "$status" in
        201) ;;
        4??)
            draft=no
            fail "Forgejo refused the draft release: HTTP $status $(message)"
            ;;
        *) fail "the draft release may not be there: HTTP $status $(message)" ;;
    esac
    draft_id=$(jq -r '.id // empty' "$work/answer")
    [ -n "$draft_id" ] || fail "Forgejo gave no ID for the draft release"
    draft=yes
    [ "$(jq -r .draft "$work/answer")" = true ] || {
        published=maybe
        fail "Forgejo made a release that is no draft"
    }
    say "draft release $draft_id"
    for file in "$dist"/scm-cli-*.tar.gz "$dist/SHA256SUMS"; do
        upload "$file"
    done
    api GET "repos/$repository/releases/$draft_id/assets"
    [ "$status" = 200 ] || fail "cannot list the files of the draft: HTTP $status $(message)"
    [ "$(jq -r '.[].name' "$work/answer" | sort)" = "$(cd "$dist" && printf '%s\n' * | sort)" ] ||
        fail "the draft does not have exactly the files of $dist"
}

# Forgejo publishes the draft when its tag arrives. So this comes after all files are there, and
# nothing can be taken back from here on.
push_tag() {
    begin "tag"
    change git tag -a "$tag" -m "scm-cli $version" "$commit"
    [ "$dry_run" = yes ] || {
        tag_here=yes
        tag_pushed=maybe
    }
    if ! change git push origin "refs/tags/$tag"; then
        remote_tag=$(git ls-remote origin "refs/tags/$tag") || fail "pushing the tag failed, and origin cannot be reached"
        if [ -z "$remote_tag" ]; then
            tag_pushed=no
            fail "origin did not take the tag"
        fi
        [ "${remote_tag%%[[:space:]]*}" = "$(git rev-parse "refs/tags/$tag")" ] ||
            fail "origin has another tag $tag"
    fi
    [ "$dry_run" = yes ] || tag_pushed=yes
}

# The push of the tag should have published the release. This makes sure of it.
publish() {
    begin "publish"
    if [ "$dry_run" = yes ]; then
        say "dry run, not done: make sure that the release is published"
        return
    fi
    printf '{"draft": false}\n' > "$work/publish.json"
    published=maybe
    api PATCH "repos/$repository/releases/$draft_id" "$work/publish.json"
    case "$status" in
        200 | 201) ;;
        4??)
            published=no
            fail "Forgejo refused to publish the release: HTTP $status $(message)"
            ;;
        *) fail "it is not known whether the release is published: HTTP $status $(message)" ;;
    esac
    api GET "repos/$repository/releases/tags/$tag"
    [ "$status" = 200 ] && [ "$(jq -r .draft "$work/answer")" = false ] ||
        fail "the release does not show as published"
}

# Lists the tag of a repository with what it points to.
tag_of() {
    GIT_TERMINAL_PROMPT=0 git ls-remote "$1" "refs/tags/$tag" "refs/tags/$tag^{}"
}

check_github() {
    begin "state of the repositories"
    # The text of the release is that of CHANGELOG.md, so it has to be merged.
    check_checkout
    write_notes

    origin_tag=$(tag_of origin) || fail "cannot reach origin"
    [ -n "$origin_tag" ] || problem "the tag $tag is not on origin"
    mirror_tag=$(tag_of "$mirror_website.git") || fail "cannot read $mirror_website"
    if [ -z "$mirror_tag" ]; then
        problem "GitHub does not have the tag $tag. The mirror has to bring it, never make it there"
    elif [ "$mirror_tag" != "$origin_tag" ]; then
        problem "the tag $tag on GitHub is not that of origin"
    fi

    gh api --hostname github.com "repos/$mirror" > "$work/answer" || fail "gh cannot read $mirror"
    [ "$(jq -r .permissions.push "$work/answer")" = true ] || problem "the login of gh cannot write to $mirror"
    gh api --hostname github.com --paginate "repos/$mirror/releases?per_page=100" > "$work/answer" ||
        fail "gh cannot list the releases of $mirror"
    releases=$(jq -r --arg tag "$tag" \
        '.[] | select(.tag_name == $tag) | (if .draft then "draft" else "published" end) + " \(.id)"' "$work/answer")
    [ -z "$releases" ] || problem "GitHub has a release for $tag: $releases"
}

# Takes the files from the release and not from the disk, so that they are those that people have.
fetch_release() {
    begin "files of the release on Forgejo"
    api GET "repos/$repository/releases/tags/$tag"
    [ "$status" = 200 ] && [ "$(jq -r .draft "$work/answer")" = false ] ||
        fail "Forgejo has no published release for $tag: HTTP $status $(message)"
    names=$(jq -r '.assets[].name' "$work/answer" | sort)
    mkdir "$work/files"
    while IFS= read -r name; do
        case "$name" in
            */*) fail "the release on Forgejo has a file that does not belong there: $name" ;;
            SHA256SUMS | "scm-cli-$version-"*.tar.gz) ;;
            *) fail "the release on Forgejo has a file that does not belong there: $name" ;;
        esac
        api GET "$website/releases/download/$tag/$name"
        [ "$status" = 200 ] || fail "cannot download $name: HTTP $status"
        mv "$work/answer" "$work/files/$name"
    done <<< "$names"
    [ -s "$work/files/SHA256SUMS" ] || fail "the release on Forgejo has no SHA256SUMS"
    [ "$( (awk '{ print $2 }' "$work/files/SHA256SUMS" && echo SHA256SUMS) | sort)" = "$names" ] ||
        fail "SHA256SUMS does not name exactly the archives on Forgejo"
    (cd "$work/files" && $checksum -c SHA256SUMS) || fail "the files on Forgejo do not fit SHA256SUMS"
}

# Makes a draft first, and publishes it only after its files came back the same.
put_on_github() {
    begin "release on GitHub"
    if [ "$dry_run" = yes ]; then
        say "dry run, not done: make a release for $tag on $mirror_website with:"
        (cd "$work/files" && ls -l)
        return
    fi
    set -- --draft --verify-tag --title "scm-cli $version" --notes-file "$work/notes.md"
    case "$version" in *-*) set -- "$@" --prerelease ;; esac
    draft=maybe
    gh release create "$tag" --repo "github.com/$mirror" "$@" "$work"/files/* < /dev/null ||
        fail "gh could not make the draft release"
    mkdir "$work/github"
    gh release download "$tag" --repo "github.com/$mirror" --dir "$work/github" < /dev/null ||
        fail "gh could not download the draft release"
    diff -r "$work/files" "$work/github" || fail "the files on GitHub are not those of Forgejo"
    published=maybe
    gh release edit "$tag" --repo "github.com/$mirror" --verify-tag --draft=false < /dev/null ||
        fail "gh could not publish the release"
    gh release view "$tag" --repo "github.com/$mirror" --json isDraft > "$work/answer" < /dev/null ||
        fail "gh cannot show the release"
    [ "$(jq -r .isDraft "$work/answer")" = false ] || fail "the release does not show as published"
}

end_dry_run() {
    if [ "$problems" -gt 0 ]; then
        say "release: the dry run found $problems problems, so a real run would stop. They are marked PROBLEM above" >&2
        exit 1
    fi
    say "The dry run found no problem"
}

copy_to_github() {
    begin "tools"
    need_commands git tea gh jq awk diff
    work=$root/target/release-github
    rm -rf "$work"
    mkdir -p "$work"
    check_github
    fetch_release
    put_on_github

    finished=yes
    rm -rf "$work"
    if [ "$dry_run" = yes ]; then
        end_dry_run
    else
        printf '\nReleased: %s\n' "$mirror_website/releases/tag/$tag"
    fi
}

main() {
    read_arguments "$@"
    trap at_exit EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    cd "$(dirname "$0")/.."
    root=$(pwd -P)
    cd "$root"
    umask 022
    export LC_ALL=C
    tag=v$version
    login=${SCM_RELEASE_TEA_LOGIN:-}
    sign_identity=${SCM_RELEASE_SIGN_IDENTITY:-}
    notary_profile=${SCM_RELEASE_NOTARY_PROFILE:-}
    if [ "$github" = yes ]; then
        copy_to_github
        return
    fi
    # In its own folder, which a new run starts from nothing, so that nothing built before is used.
    # The archives of a real run stay when a dry run follows.
    work=$root/target/release-work
    dist=$root/target/release-archives/$version
    [ "$dry_run" = no ] || dist=$dist-dry-run

    check_tools
    rm -rf "$work"
    mkdir -p "$work"
    check_repository
    rm -rf "$dist"
    mkdir -p "$dist"
    build
    sign
    pack
    verify
    make_draft
    push_tag
    publish

    finished=yes
    rm -rf "$work"
    printf '\nThe archives are in %s\n' "$dist"
    if [ "$dry_run" = no ]; then
        say "Released: $website/releases/tag/$tag"
        say "Next: put it on GitHub too, and raise the version in Cargo.toml (docs/RELEASING.md, \"After a release\")"
    else
        end_dry_run
    fi
}

# Everything is read before anything runs.
main "$@"
exit
