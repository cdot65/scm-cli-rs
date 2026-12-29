#!/usr/bin/env bash
# Tests scripts/release.sh in throwaway repositories, with fake tools in PATH: that it refuses what
# it has to, that a dry run changes nothing, and what a whole release does. It needs git and jq, but
# no network, no Rust and no Mac.
# Usage: release.test.sh
set -euo pipefail

scripts=$(cd "$(dirname "$0")/.." && pwd)
sandbox=$(mktemp -d)
sandbox=$(cd "$sandbox" && pwd -P)
# Nothing here may read or write the git settings of whoever runs this.
unset XDG_CONFIG_HOME GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
export LC_ALL=C GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=$sandbox/gitconfig
trap 'rm -rf "$sandbox"' EXIT
real_git=$(command -v git)
command -v jq > /dev/null || {
    echo "jq is missing" >&2
    exit 1
}
failures=0
count=0

fake() {
    cat > "$sandbox/bin/$1"
    chmod +x "$sandbox/bin/$1"
}

mkdir "$sandbox/bin"
# Each fake writes what it was asked to do into $LOG. The files in $STATE say how it answers.
fake uname << 'FAKE'
#!/usr/bin/env bash
case "$1" in -s) echo "${FAKE_SYSTEM% *}" ;; -m) echo "${FAKE_SYSTEM#* }" ;; esac
FAKE
fake git << FAKE
#!/usr/bin/env bash
case "\$1 \${2:-}" in
    "push "*)
        echo "git \$*" >> "\$LOG"
        [ ! -e "\$STATE/push-fails" ] || exit 1
        ;;
    "ls-remote "*)
        if [ -e "\$STATE/origin-goes-away" ] && grep -q '^git push' "\$LOG"; then exit 1; fi
        ;;
    "tag "*) echo "git \$*" >> "\$LOG" ;;
esac
exec "$real_git" "\$@"
FAKE
fake rustup << 'FAKE'
#!/usr/bin/env bash
printf '%s\n' x86_64-unknown-linux-musl aarch64-unknown-linux-musl aarch64-apple-darwin
FAKE
fake rustc << 'FAKE'
#!/usr/bin/env bash
echo "rustc $RUSTUP_TOOLCHAIN (fake)"
FAKE
fake zig << 'FAKE'
#!/usr/bin/env bash
echo 0.0.0
FAKE
fake cargo-zigbuild << 'FAKE'
#!/usr/bin/env bash
echo cargo-zigbuild 0.0.0
FAKE
fake cargo << 'FAKE'
#!/usr/bin/env bash
echo "cargo $*" >> "$LOG"
target=${*: -1}
mkdir -p "$CARGO_TARGET_DIR/$target/release"
{
    echo "scm for $target"
    [ ! -e "$STATE/local-path" ] || echo "$HOME/.cargo/registry/src/lib.rs"
} > "$CARGO_TARGET_DIR/$target/release/scm"
chmod +x "$CARGO_TARGET_DIR/$target/release/scm"
FAKE
fake tea << 'FAKE'
#!/usr/bin/env bash
echo "tea $*" >> "$LOG"
answer() {
    printf 'HTTP/1.1 %s Fake\r\n' "$1" >&2
    cat
}
if [ "$1" = releases ]; then
    file=${*: -1}
    # The real one does not find the repository of a checkout with another SSH host than its login.
    [[ "$*" == "releases assets create --repo cdot.io/scm-cli-rs "* ]] || {
        echo "Error: remote repository required" >&2
        exit 1
    }
    [ ! -e "$STATE/upload-fails" ] || exit 1
    jq -n --arg name "${file##*/}" --argjson size "$(wc -c < "$file")" '{name: $name, size: $size}' >> "$STATE/assets"
    mkdir -p "$STATE/files"
    cp "$file" "$STATE/files/"
    exit
fi
method=GET
data=
previous=
for argument in "$@"; do
    case "$previous" in -X) method=$argument ;; -d) data=${argument#@} ;; esac
    previous=$argument
done
draft=true
[ ! -e "$STATE/published" ] || draft=false
case "$method $argument" in
    "GET repos/cdot.io/scm-cli-rs")
        echo '{"html_url": "https://git.cdot.io/cdot.io/scm-cli-rs", "permissions": {"push": true}}' | answer 200
        ;;
    "GET "*"/releases?"*"page=1")
        if [ -e "$STATE/releases" ]; then answer 200 < "$STATE/releases"; else echo '[]' | answer 200; fi
        ;;
    "GET "*"/releases?"*) echo '[]' | answer 200 ;;
    "GET "*"/status?"*) answer 200 < "$STATE/ci" ;;
    "GET "*"/assets")
        touch "$STATE/assets"
        jq -s . "$STATE/assets" | answer 200
        ;;
    "GET "*"/releases/tags/"*)
        touch "$STATE/assets"
        jq -s --argjson draft "$draft" '{draft: $draft, assets: .}' "$STATE/assets" | answer 200
        ;;
    "GET https://git.cdot.io/cdot.io/scm-cli-rs/releases/download/v$FAKE_VERSION/"*)
        answer 200 < "$STATE/files/${argument##*/}"
        ;;
    "POST "*"/releases")
        if [ -e "$STATE/draft-refused" ]; then
            echo '{"message": "no write access"}' | answer 403
        else
            cp "$data" "$STATE/draft"
            echo '{"id": 7, "draft": true}' | answer 201
        fi
        ;;
    "PATCH "*"/releases/7")
        if [ -e "$STATE/publish-fails" ]; then
            echo '{"message": "no"}' | answer 403
        else
            touch "$STATE/published"
            echo '{"id": 7, "draft": false}' | answer 200
        fi
        ;;
    *) echo '{"message": "the fake does not know this"}' | answer 500 ;;
esac
FAKE
# The files of its release are in $STATE/github, and $STATE/github-published says that it is no draft.
fake gh << 'FAKE'
#!/usr/bin/env bash
echo "gh $*" >> "$LOG"
case "$1 $2" in
    "api "*)
        [[ "$*" == *"--hostname github.com "* ]] || exit 1
        case "${*: -1}" in
            repos/cdot65/scm-cli-rs)
                push=true
                [ ! -e "$STATE/github-read-only" ] || push=false
                echo "{\"permissions\": {\"push\": $push}}"
                ;;
            "repos/cdot65/scm-cli-rs/releases?per_page=100")
                # Without it, the real one shows only the first page.
                [[ "$*" == *" --paginate "* ]] || exit 1
                if [ -e "$STATE/github-releases" ]; then cat "$STATE/github-releases"; else echo '[]'; fi
                ;;
            *) exit 1 ;;
        esac
        exit
        ;;
esac
[[ "$*" == "release "*" v$FAKE_VERSION --repo github.com/cdot65/scm-cli-rs "* ]] || exit 1
case "$2" in
    create)
        [ ! -e "$STATE/github-refuses" ] || exit 1
        [[ "$*" == *" --draft "* && "$*" == *" --verify-tag "* ]] || exit 1
        mkdir "$STATE/github"
        previous=
        for argument in "$@"; do
            case "$argument" in */scm-cli-*.tar.gz | */SHA256SUMS) cp "$argument" "$STATE/github/" ;; esac
            [ "$previous" != --notes-file ] || cp "$argument" "$STATE/github-notes"
            previous=$argument
        done
        ;;
    download)
        cp "$STATE"/github/* "${*: -1}/"
        [ ! -e "$STATE/github-breaks-files" ] || echo broken >> "${*: -1}/scm-cli-0.1.0-aarch64-apple-darwin.tar.gz"
        ;;
    edit)
        [ ! -e "$STATE/github-publish-fails" ] || exit 1
        # Another edit leaves the release a draft.
        [[ "$*" != *" --draft=false"* ]] || [ -e "$STATE/github-stays-draft" ] || touch "$STATE/github-published"
        ;;
    view)
        draft=true
        [ ! -e "$STATE/github-published" ] || draft=false
        echo "{\"isDraft\": $draft}"
        ;;
    *) exit 1 ;;
esac
FAKE
fake security << 'FAKE'
#!/usr/bin/env bash
echo "  1) 0000 \"Developer ID Application: Example (TEAM)\""
FAKE
fake codesign << 'FAKE'
#!/usr/bin/env bash
echo "codesign $*" >> "$LOG"
file=${*: -1}
case "$1" in
    --force) [ -e "$STATE/signing-does-nothing" ] || echo signed >> "$file" ;;
    --display)
        if grep -q '^signed$' "$file"; then
            printf '%s\n' "Identifier=io.cdot.scm" \
                "CodeDirectory v=20500 size=1 flags=0x10000(runtime) hashes=1+1 location=embedded" \
                "Authority=Developer ID Application: Example (TEAM)" "Timestamp=1 Jan 2026" >&2
        else
            printf '%s\n' "Identifier=scm" \
                "CodeDirectory v=20400 size=1 flags=0x20002(adhoc,linker-signed) hashes=1+1 location=embedded" \
                "Signature=adhoc" >&2
        fi
        ;;
esac
FAKE
fake xcrun << 'FAKE'
#!/usr/bin/env bash
echo "xcrun $*" >> "$LOG"
if [ "$2" = submit ]; then
    status=Accepted
    [ ! -e "$STATE/notary-refuses" ] || status=Invalid
    echo "{\"id\": \"1234\", \"status\": \"$status\"}"
fi
FAKE
fake ditto << 'FAKE'
#!/usr/bin/env bash
cp "${@: -2:1}" "${@: -1}"
FAKE
for tool in lipo otool; do
    printf '#!/usr/bin/env bash\n' | fake "$tool"
done

ci_status() {
    jq -n --arg musl "$1" '{statuses: ([
        ("linux", "docs", "macos") as $job | {id: 2, context: "CI / \($job) (push)", status: "success"}
    ] + [
        {id: 1, context: "CI / musl (push)", status: "pending"},
        {id: 3, context: "CI / musl (push)", status: $musl},
        {id: 4, context: "CI / musl (pull_request)", status: "success"}
    ])}' > "$STATE/ci"
}

# Makes a repository in which a release of the version $2, or 0.1.0, works, for the test called $1.
prepare() {
    count=$((count + 1))
    test_name=$1
    folder=$sandbox/$count
    checkout=$folder/checkout
    export LOG=$folder/log STATE=$folder/state FAKE_SYSTEM="Darwin arm64" HOME=$folder/home
    export FAKE_VERSION=${2:-0.1.0}
    export SCM_RELEASE_SIGN_IDENTITY="Developer ID Application: Example (TEAM)"
    export SCM_RELEASE_NOTARY_PROFILE=example
    unset SCM_RELEASE_TEA_LOGIN CARGO_HOME RUSTUP_HOME
    mkdir -p "$STATE" "$HOME" "$checkout/scripts/ci" "$checkout/.forgejo/workflows"
    : > "$LOG"
    ci_status success
    export GIT_CONFIG_GLOBAL=$folder/gitconfig
    git config --file "$GIT_CONFIG_GLOBAL" user.name Test
    git config --file "$GIT_CONFIG_GLOBAL" user.email test@example.com
    git config --file "$GIT_CONFIG_GLOBAL" init.defaultBranch main
    git config --file "$GIT_CONFIG_GLOBAL" "url.$folder/origin.git.insteadOf" ssh://git@example.com/cdot.io/scm-cli-rs.git
    git config --file "$GIT_CONFIG_GLOBAL" "url.$folder/github.git.insteadOf" https://github.com/cdot65/scm-cli-rs.git
    cp "$scripts/release.sh" "$checkout/scripts/"
    # The programs are fakes, so there is nothing to read in them.
    for check in static macos; do
        # shellcheck disable=SC2016 # The program that this writes expands them.
        printf '#!/usr/bin/env bash\necho "%s $*" >> "$LOG"\n' "$check" > "$checkout/scripts/ci/check-$check-binary.sh"
        chmod +x "$checkout/scripts/ci/check-$check-binary.sh"
    done
    printf 'env:\n  RUST_VERSION: "1.2.3"\n' > "$checkout/.forgejo/workflows/ci.yml"
    printf '[workspace.package]\nversion = "%s"\n\n[other]\nversion = "9.9.9"\n' "$FAKE_VERSION" > "$checkout/Cargo.toml"
    printf '/target/\n' > "$checkout/.gitignore"
    printf '# Changelog\n\n## 0.2.0\n\nLater.\n\n## %s (2026-01-01)\n\nThe first one.\n\n## 0.0.1\n\nEarlier.\n' \
        "$FAKE_VERSION" > "$checkout/CHANGELOG.md"
    for document in README.md LICENSE NOTICE THIRD-PARTY-LICENSES.txt; do
        echo "$document" > "$checkout/$document"
    done
    git init --quiet --bare "$folder/origin.git"
    git init --quiet --bare "$folder/github.git"
    cd "$checkout"
    git init --quiet
    git remote add origin ssh://git@example.com/cdot.io/scm-cli-rs.git
    save
}

# Commits everything, on main of origin too.
save() {
    git add --all
    git commit --quiet --message "Change"
    "$real_git" push --quiet origin HEAD:main
}

release() {
    code=0
    PATH=$sandbox/bin:$PATH "$BASH" scripts/release.sh "$@" > "$folder/output" 2>&1 < /dev/null || code=$?
}

wrong() {
    printf 'FAILED: %s: %s\n' "$test_name" "$1" >&2
    sed 's/^/    /' "$folder/output" >&2
    failures=$((failures + 1))
}

exits() {
    [ "$code" = "$1" ] || wrong "it exited with $code, expected $1"
}

says() {
    grep -F -q -- "$1" "$folder/output" || wrong "it does not say: $1"
}

did() {
    grep -E -q -- "$1" "$LOG" || wrong "it never ran: $1"
}

changed_nothing() {
    if grep -E '^(git (push|tag)|codesign --force|xcrun notarytool submit|tea releases|tea .*-X (POST|PATCH|PUT|DELETE)|gh release (create|edit|upload|delete))' "$LOG"; then
        wrong "it signed, uploaded, tagged or published"
    fi
    [ -z "$("$real_git" --git-dir "$folder/origin.git" tag)" ] || [ -n "${tag_was_there:-}" ] ||
        wrong "there is a tag on origin"
}

# A real run refuses before it builds. A dry run says the same, builds, and fails at the end.
refuses() {
    release 0.1.0
    exits 1
    says "$1"
    says "nothing was uploaded, tagged or published"
    changed_nothing
    ! grep -q '^cargo' "$LOG" || wrong "it built"
    release 0.1.0 --dry-run
    exits 1
    says "PROBLEM: "
    says "$1"
    says "so a real run would stop"
    did '^cargo zigbuild'
    changed_nothing
}

prepare "a dry run"
release 0.1.0 --dry-run
exits 0
says "The dry run found no problem"
says "NOT signed"
did '^cargo build .*--locked .*aarch64-apple-darwin$'
did '^cargo zigbuild .*--locked .*x86_64-unknown-linux-musl$'
did '^cargo zigbuild .*--locked .*aarch64-unknown-linux-musl$'
changed_nothing

prepare "a dry run on Linux, twice"
export FAKE_SYSTEM="Linux x86_64"
unset SCM_RELEASE_SIGN_IDENTITY SCM_RELEASE_NOTARY_PROFILE
release 0.1.0 --dry-run --linux-only
exits 0
changed_nothing
archives=target/release-archives/0.1.0-dry-run
[ "$(cd "$archives" && printf '%s ' *)" = "SHA256SUMS scm-cli-0.1.0-aarch64-unknown-linux-musl.tar.gz scm-cli-0.1.0-x86_64-unknown-linux-musl.tar.gz " ] ||
    wrong "it made other files"
cp "$archives/SHA256SUMS" "$folder/first"
touch README.md
release 0.1.0 --dry-run --linux-only
exits 0
cmp "$folder/first" "$archives/SHA256SUMS" || wrong "the same input gave other archives"

prepare "macOS programs on Linux"
export FAKE_SYSTEM="Linux x86_64"
release 0.1.0
exits 1
says "only --linux-only works"

prepare "a release"
export SCM_RELEASE_TEA_LOGIN=example
release 0.1.0
exits 0
did '^codesign --force --options runtime --timestamp '
did '^xcrun notarytool submit '
did '^tea releases assets create --repo cdot.io/scm-cli-rs --login example v0.1.0 .*/SHA256SUMS$'
did '^git push origin refs/tags/v0.1.0$'
[ -e "$STATE/published" ] || wrong "the release is still a draft"
[ "$(jq -r .name "$STATE/assets" | sort | tr '\n' ' ')" = "SHA256SUMS scm-cli-0.1.0-aarch64-apple-darwin.tar.gz scm-cli-0.1.0-aarch64-unknown-linux-musl.tar.gz scm-cli-0.1.0-x86_64-unknown-linux-musl.tar.gz " ] ||
    wrong "it uploaded other files"
[ "$(jq -r .body "$STATE/draft" | tr -d '\n')" = "The first one." ] || wrong "the release notes are wrong"
[ "$("$real_git" --git-dir "$folder/origin.git" rev-parse 'v0.1.0^{commit}')" = "$(git rev-parse HEAD)" ] ||
    wrong "the tag is on another commit"
order=$(grep -n -E '^(tea api .*-X POST|tea releases .*SHA256SUMS|git push|tea api .*-X PATCH)' "$LOG" | cut -d ' ' -f 1,2 | cut -d : -f 2 | tr '\n' ' ' || true)
[ "$order" = "tea api tea releases git push tea api " ] || wrong "the order is wrong: $order"

prepare "a dirty checkout"
echo change >> README.md
refuses "the checkout is not clean"

prepare "another branch"
git checkout --quiet -b other
refuses "this is other, not main"

prepare "a commit that is not on origin"
git commit --quiet --allow-empty --message "Local"
refuses "HEAD is not main of origin"

prepare "another version"
sed 's/0\.1\.0/0.1.1/' Cargo.toml > new
mv new Cargo.toml
save
refuses "Cargo.toml has the version 0.1.1, not 0.1.0"

prepare "a tag here"
git tag v0.1.0
refuses "the tag v0.1.0 exists in this checkout"

prepare "a tag on origin"
"$real_git" --git-dir "$folder/origin.git" tag v0.1.0 main
tag_was_there=yes
refuses "the tag v0.1.0 exists on origin"
tag_was_there=

prepare "a release that is there"
echo '[{"id": 5, "tag_name": "v0.1.0", "draft": true}]' > "$STATE/releases"
refuses "Forgejo has a release for v0.1.0: draft 5"

for result in failure pending; do
    prepare "CI with the status $result"
    ci_status "$result"
    refuses "the CI job musl is '$result'"
done

prepare "CI that never ran"
echo '{"statuses": null}' > "$STATE/ci"
refuses "the CI job linux is 'missing'"

prepare "no release notes"
printf '## 0.1.0\n\n## 0.0.1\n\nEarlier.\n' > CHANGELOG.md
save
refuses "CHANGELOG.md has no section '## 0.1.0', or it is empty"

prepare "no certificate"
export SCM_RELEASE_SIGN_IDENTITY="Somebody else"
refuses "no valid certificate"

for document in NOTICE THIRD-PARTY-LICENSES.txt; do
    prepare "no $document"
    git rm --quiet "$document"
    save
    for flag in "" --dry-run; do
        release 0.1.0 ${flag:+"$flag"}
        exits 1
        says "$document is missing"
        changed_nothing
    done
done

prepare "a local path in the program"
touch "$STATE/local-path"
for flag in "" --dry-run; do
    release 0.1.0 ${flag:+"$flag"}
    exits 1
    says "has a local path in it"
    changed_nothing
done

prepare "a macOS program that is not signed"
touch "$STATE/signing-does-nothing"
release 0.1.0
exits 1
says "is not signed with a Developer ID certificate"
[ ! -e "$STATE/draft" ] || wrong "it made a draft"
[ -z "$(ls target/release-archives/0.1.0)" ] || wrong "it packed"

prepare "a program that Apple does not accept"
touch "$STATE/notary-refuses"
release 0.1.0
exits 1
says "the status is 'Invalid'"
did '^xcrun notarytool log 1234 '
[ ! -e "$STATE/draft" ] || wrong "it made a draft"
[ -z "$(ls target/release-archives/0.1.0)" ] || wrong "it packed"

prepare "a login that cannot write"
touch "$STATE/draft-refused"
release 0.1.0
exits 1
says "HTTP 403 no write access"
says "nothing was uploaded, tagged or published"

prepare "an upload that fails"
touch "$STATE/upload-fails"
release 0.1.0
exits 1
says "the draft release 7 for v0.1.0 is left"
says "no tag is on origin"
! grep -q '^git' "$LOG" || wrong "it tagged"

prepare "a tag that origin does not take"
touch "$STATE/push-fails"
release 0.1.0
exits 1
says "the draft release 7 for v0.1.0 is left"
says "git tag -d v0.1.0"
[ ! -e "$STATE/published" ] || wrong "it published"

prepare "a draft that cannot be published"
touch "$STATE/publish-fails"
release 0.1.0
exits 1
says "the tag v0.1.0 is on origin, and the release 7 has all files. It may be public already"

prepare "a tag of which nobody knows whether origin has it"
touch "$STATE/push-fails" "$STATE/origin-goes-away"
release 0.1.0
exits 1
says "it is not known whether the tag v0.1.0 is on origin. If it is, the release 7 may be public already"
[ ! -e "$STATE/published" ] || wrong "it published"

# Makes a release on Forgejo as prepare says, with a mirror that has the tag, and forgets how.
prepare_github() {
    prepare "$@"
    release "$FAKE_VERSION"
    exits 0
    ! grep -q '^gh ' "$LOG" || wrong "a release on Forgejo used gh"
    mirror
    : > "$LOG"
}

mirror() {
    "$real_git" --git-dir "$folder/origin.git" push --quiet --mirror "$folder/github.git"
}

# A real run refuses before it uploads. A dry run says the same and fails too.
refuses_github() {
    for flag in "" --dry-run; do
        release 0.1.0 --github ${flag:+"$flag"}
        exits 1
        says "$1"
        tag_was_there=yes
        changed_nothing
        tag_was_there=
        [ ! -e "$STATE/github" ] || wrong "it made a release on GitHub"
    done
}

prepare_github "the same release on GitHub"
# Later work on main changes nothing about it, and a Mac is not needed.
echo later >> README.md
save
mirror
export FAKE_SYSTEM="Linux aarch64"
release 0.1.0 --github --dry-run
exits 0
says "The dry run found no problem"
tag_was_there=yes
changed_nothing
tag_was_there=
release 0.1.0 --github
exits 0
says "Released: https://github.com/cdot65/scm-cli-rs/releases/tag/v0.1.0"
diff -r "$STATE/files" "$STATE/github" > /dev/null || wrong "GitHub has other files than Forgejo"
[ "$(cd "$STATE/github" && printf '%s\n' * | wc -l)" -eq 4 ] || wrong "GitHub does not have four files"
[ "$(tr -d '\n' < "$STATE/github-notes")" = "The first one." ] || wrong "the release notes are wrong"
[ -e "$STATE/github-published" ] || wrong "the release on GitHub is still a draft"
order=$(grep -o -E '^gh release [a-z]+' "$LOG" | cut -d ' ' -f 3 | tr '\n' ' ')
[ "$order" = "create download edit view " ] || wrong "the order is wrong: $order"
! grep -q '^gh release create .* --prerelease' "$LOG" || wrong "it is marked as a prerelease"
! grep -E -q '^(cargo|codesign|xcrun|git|tea releases|tea .*-X (POST|PATCH|PUT|DELETE))' "$LOG" ||
    wrong "it did more than to copy the release"

prepare_github "a prerelease on GitHub" 0.2.0-rc.1
release 0.2.0-rc.1 --github
exits 0
did '^gh release create .* --prerelease '
[ -e "$STATE/github-published" ] || wrong "the release on GitHub is still a draft"

prepare_github "a tag that is not on GitHub"
"$real_git" --git-dir "$folder/github.git" tag -d v0.1.0 > /dev/null
refuses_github "GitHub does not have the tag v0.1.0"

prepare_github "a tag that is another commit on GitHub"
"$real_git" --git-dir "$folder/github.git" tag -f v0.1.0 \
    "$("$real_git" --git-dir "$folder/github.git" commit-tree -m Other 'main^{tree}')" > /dev/null
refuses_github "the tag v0.1.0 on GitHub is not that of origin"

for draft in true false; do
    prepare_github "a release that is on GitHub, draft $draft"
    echo "[{\"id\": 5, \"tag_name\": \"v0.1.0\", \"draft\": $draft}]" > "$STATE/github-releases"
    refuses_github "GitHub has a release for v0.1.0"
done

prepare_github "a login of gh that cannot write"
touch "$STATE/github-read-only"
refuses_github "the login of gh cannot write to cdot65/scm-cli-rs"

prepare_github "a release that is still a draft on Forgejo"
rm "$STATE/published"
refuses_github "Forgejo has no published release for v0.1.0"

prepare_github "a file that does not fit its checksum"
echo broken >> "$STATE/files/scm-cli-0.1.0-aarch64-apple-darwin.tar.gz"
refuses_github "the files on Forgejo do not fit SHA256SUMS"

prepare_github "a file without a checksum"
echo '{"name": "scm-cli-0.1.0-other.tar.gz", "size": 1}' >> "$STATE/assets"
echo > "$STATE/files/scm-cli-0.1.0-other.tar.gz"
refuses_github "SHA256SUMS does not name exactly the archives on Forgejo"

prepare_github "a file that does not belong to a release"
echo '{"name": "../notes", "size": 1}' >> "$STATE/assets"
refuses_github "the release on Forgejo has a file that does not belong there: ../notes"

prepare_github "notes that are not merged"
echo change >> CHANGELOG.md
refuses_github "the checkout is not clean"

prepare_github "a draft that GitHub does not take"
touch "$STATE/github-refuses"
release 0.1.0 --github
exits 1
says "a draft release for v0.1.0 may be left on GitHub"

prepare_github "files that are broken on GitHub"
touch "$STATE/github-breaks-files"
release 0.1.0 --github
exits 1
says "the files on GitHub are not those of Forgejo"
says "a draft release for v0.1.0 may be left on GitHub"
[ ! -e "$STATE/github-published" ] || wrong "it published"

prepare_github "a draft on GitHub that cannot be published"
touch "$STATE/github-publish-fails"
release 0.1.0 --github
exits 1
says "v0.1.0 may be public on GitHub already"

prepare_github "a release on GitHub that is still a draft after publishing it"
touch "$STATE/github-stays-draft"
release 0.1.0 --github
exits 1
says "the release does not show as published"
says "v0.1.0 may be public on GitHub already"

prepare "wrong arguments"
for arguments in "" "v0.1.0" "0.1.0 0.2.0" "0.1.0 --force" "0.1.0 --github --linux-only"; do
    # shellcheck disable=SC2086 # Each word is an argument.
    release $arguments
    exits 2
    says "usage: "
done

if [ "$failures" -gt 0 ]; then
    echo "$failures checks of release.sh failed" >&2
    exit 1
fi
echo "release.sh passes all $count tests"
