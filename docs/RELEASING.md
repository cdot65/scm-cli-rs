# Making a release

This page is for the maintainer. [scripts/release.sh](../scripts/release.sh) makes a release on one computer and publishes it on [Forgejo](https://git.cdot.io/cdot.io/scm-cli-rs/releases), and then puts the same files on [GitHub](https://github.com/cdot65/scm-cli-rs/releases), where people download them. CI does not take part, because no job may have a signing key or a token.

```sh
scripts/release.sh <version> [--dry-run] [--linux-only]
scripts/release.sh <version> --github [--dry-run]
```

On Forgejo, only people with an account can download it. On GitHub everybody can, as soon as the second command has run. npm, Homebrew and crates.io are not part of it.

| File | For |
|---|---|
| `scm-cli-<version>-aarch64-apple-darwin.tar.gz` | Apple Silicon Macs, signed and notarised |
| `scm-cli-<version>-x86_64-unknown-linux-musl.tar.gz` | Linux on x86_64, any distribution |
| `scm-cli-<version>-aarch64-unknown-linux-musl.tar.gz` | Linux on arm64, any distribution |
| `SHA256SUMS` | The checksums of the archives |

Each archive has one folder with `scm`, `README.md`, `LICENSE`, `NOTICE` and `THIRD-PARTY-LICENSES.txt`.

A macOS program that is not signed is never released. If signing is not possible, release with `--linux-only`. Files cannot be added to that release with the script later: macOS then comes with the next version.

## The release Mac

A full release is normally made on a Mac that is set up for it, over SSH and with nobody at its screen. `release-mac` starts it from the maintainer's Linux computer, and an agent there can do that too:

```sh
release-mac scm-cli-rs <version> --dry-run
release-mac scm-cli-rs <version>
```

**Every release needs the maintainer's explicit OK, for this version.** That an agent can sign is no permission to release. An OK for one version is none for the next, and a dry run that passed or a merged pull request is no OK either.

`release-mac` and the scripts that set the Mac up are in a private repository of the maintainer, because this one is public. Its README has the names and paths that are missing here. This is how it works:

- A user of its own makes the releases. It is no administrator, no job of CI ever runs as it, and nobody else on that Mac can open its home folder. It is let in with one SSH key only.
- It has a keychain of its own, with the certificate, the notary login, the token and the SSH key for `origin`. The password of the keychain is not on that Mac.
- `release-mac` unlocks the keychain, clones `main` afresh, sets the [variables](#set-up-once), runs `scripts/release.sh`, and locks the keychain again however the run ends.
- It has no login for GitHub. `--github` runs [on another computer](#put-it-on-github).

During a run, the build scripts of all dependencies run as that user while its keychain is open. That is the same on any Mac that builds and signs, and one more reason to look at new dependencies.

| Command | What it does |
|---|---|
| `release-mac --status` | Shows the last run, and every real run that failed or was cut off and that nobody has looked at. It exits with 1 if there is one |
| `release-mac --follow` | Shows a run from its start until it ends. A run goes on when the connection is lost |
| `release-mac --log <run>` | Prints the log of a run |
| `release-mac --stop` | Ends the run, as Ctrl-C ends the script |
| `release-mac --acknowledge <run>` | Says that somebody has [cleaned up](#when-it-stops) after a real run. Before that, no other real run starts |
| `release-mac --self-test` | Signs a small program, has Apple notarise it and checks it. It releases nothing |

### Keep it working

Run `release-mac --self-test` after each of these, and then a dry run.

| What | When | How |
|---|---|---|
| The certificate | Before it ends. The self-test and a dry run fail when it has ended. The one of 2026-12-30 ends on 2027-02-01 | `setup/renew-certificate.sh` in the private repository. The account holder uploads the request that it makes to Apple, and gives it the certificate. Do not revoke the old one: that breaks programs that people already have |
| The notary login | When Apple refuses it. It is an App Store Connect API key, which has no end date | Make a team key with the role Developer in App Store Connect, store it, and run `bin/load-credentials.py notary` |
| The token | When Forgejo refuses it | `setup/setup.sh --token`, then `bin/load-credentials.py forgejo-token` |
| Rust | When `RUST_VERSION` in `ci.yml` changes. `release-mac` then says which version is missing | `bin/deploy.sh <that version>` |

### Remove it

`setup/setup.sh --uninstall` in the private repository removes the user, its home folder with the keychain, and its rule for SSH. Then delete its deploy key and its token in Forgejo, and the password of the keychain where it is stored. Do not revoke the certificate.

### The fallback

The maintainer's own Mac can still make releases, as before. It is set up as the next section says, and nothing on it depends on the release Mac. Use only one of the two for a version.

## Set up once

This is for a computer on which you run `scripts/release.sh` yourself: the fallback, or Linux with `--linux-only`. The release Mac has all of it already.

A full release needs an Apple Silicon Mac. A release with `--linux-only` works there and on Linux x86_64, without the two rows about Apple.

| What | Set it up | Check it |
|---|---|---|
| Rust from `rustup`, in the version of `RUST_VERSION` in [ci.yml](../.forgejo/workflows/ci.yml) | `rustup toolchain install <that version>` | `rustup toolchain list` |
| The targets | `rustup target add --toolchain <that version> x86_64-unknown-linux-musl aarch64-unknown-linux-musl aarch64-apple-darwin` | `rustup target list --installed --toolchain <that version>` |
| `zig` and `cargo-zigbuild`, which build for Linux | Your package manager for `zig`, and `cargo install --locked cargo-zigbuild` | `zig version`, `cargo-zigbuild --version` |
| `jq` | Your package manager. New versions of macOS have it | `jq --version` |
| Push access to `origin` with SSH | An SSH key in Forgejo | `git ls-remote origin` |
| `tea` with a login that can write | See [The token](#the-token) | `tea api repos/cdot.io/scm-cli-rs \| jq .permissions` says `"push": true` |
| `gh` 2.x with a login that can write to `cdot65/scm-cli-rs`, only for `--github` | `gh auth login` | `gh api repos/cdot65/scm-cli-rs --jq .permissions.push` says `true` |
| Apple's command line tools | `xcode-select --install` | `xcrun notarytool --version` |
| A "Developer ID Application" certificate with its private key, in the login keychain | See [The certificate](#the-certificate) | `security find-identity -v -p codesigning` lists it |
| The login for Apple's notary service, in the keychain | See [The notary login](#the-notary-login) | `xcrun notarytool history --keychain-profile <profile>` shows a list, also an empty one |

These variables say which of them to use. The script has no default for a name of a person or a team, and no secret belongs into a variable:

| Variable | Value | Needed |
|---|---|---|
| `SCM_RELEASE_SIGN_IDENTITY` | The name of the certificate as `security find-identity` prints it, or its fingerprint | For macOS |
| `SCM_RELEASE_NOTARY_PROFILE` | The name you gave the notary login | For macOS |
| `SCM_RELEASE_TEA_LOGIN` | The name of the login in `tea` | Only if `tea` does not choose the right one by itself |

Never commit their values.

### The token

The script reaches Forgejo only through `tea`, which this project uses anyway. So there is one login for macOS and Linux, the script never holds the token, and the token is in no command line and no output.

1. In Forgejo, open Settings, Applications, and make a token that can read and write repositories (`write:repository`) and read your user (`read:user`).
2. Run `tea login add` and answer its questions. Do not use its `--token` flag: other programs can see a command line.

`tea` keeps the token in a file in your home folder. Only you should be able to read that file.

A dry run checks that the account can write, but it cannot see whether the token may. If the token may not, a real run stops when it makes the draft, and nothing is left behind.

### The certificate

Only the account holder of an Apple developer team can make a "Developer ID Application" certificate: in Xcode under Settings, Accounts, Manage Certificates, or on Apple's developer site. Another kind, such as "Apple Development", is refused. Keep a copy of the certificate with its private key in a safe place.

The Mac may also be the [build host of CI](macos-build-host.md). Its jobs run as another user, who must never be able to read the keychain with the certificate.

### The notary login

```sh
xcrun notarytool store-credentials <profile>
```

It asks for the Apple account, the team and an app-specific password, and keeps them in the keychain. Give only the profile name on the command line. The password is made on the site of the Apple account, and stops working when the password of the account is changed.

## Make a release

1. Put the version into `Cargo.toml` (`[workspace.package]`), if it is not there yet, and run `cargo check` so that `Cargo.lock` follows.
2. Write the section `## <version>` in `CHANGELOG.md`. The text up to the next `## ` becomes the release notes. Put the date behind the version, as in `## 0.1.0 (2027-01-31)`. The script does not notice if it is missing.
3. Run `cargo run --locked --package scm-cli-licences -- --check`. If the dependencies have changed, look at `NOTICE` too.
4. Merge that through a pull request, and wait until CI has passed **for the push to `main`**. The run of the pull request does not count, because it may have used a cache.
5. Only on the fallback: run `git switch main && git pull --ff-only`. `git status` has to be clean, also of files that git does not know.
6. Run `release-mac scm-cli-rs <version> --dry-run`, or `scripts/release.sh <version> --dry-run` on the fallback. It has to end with `The dry run found no problem`.
7. With the maintainer's OK for this version, run the same without `--dry-run`. It builds everything again. Apple usually answers in a few minutes, but can take longer.
8. [Test the archives](#test-an-archive), downloaded from the release and not taken from your disk.
9. [Put it on GitHub](#put-it-on-github).
10. Do what is under [After a release](#after-a-release).

Never run the script with `bash -x`.

### What it does

It stops at the first error. A dry run goes on after a check of the repository that fails, reports every one as `PROBLEM`, and then exits with 1.

| Step | What happens | In a dry run |
|---|---|---|
| Tools | The computer, the programs, the Rust version of CI and the targets | The same |
| State of the repository | On `main`, clean, equal to `main` of `origin`; the version is that of `Cargo.toml`; no tag, release or draft for it; the release notes and the files for the archives are there; the account can write; the CI jobs `linux`, `musl`, `docs` and `macos` passed for this commit; the certificate and the notary login work | The same |
| Build | From nothing, in `target/release-work`, with `--locked`. Then it checks each program: architecture, version, libraries, and that no path of this computer is in it | The same |
| Sign and notarise macOS | With the hardened runtime and a time stamp. It goes on only if Apple's answer is `Accepted` | Only says so |
| Pack | Into `target/release-archives/<version>` | The same, into `<version>-dry-run`. The macOS program there is **not signed**: give it to nobody |
| Verify | Unpacks each archive, compares it with what went in, and checks the program and its signature again | The same, but for the signature |
| Draft release | Makes a draft, which only people with write access see, uploads the files, and compares their names and sizes | Only says so |
| Tag | Makes `v<version>` on this commit and pushes it. **This publishes the release**: Forgejo turns a draft into a release when its tag arrives | Only says so |
| Publish | Makes sure that the release is published | Only says so |

### Put it on GitHub

GitHub has a mirror of the repository, which Forgejo pushes. The script never makes a tag there: it waits for the one of the mirror. Test the archives first, because this makes them public.

1. Run `scripts/release.sh <version> --github --dry-run`, on `main`, clean and equal to `main` of `origin`. Any computer with `git`, `tea`, `gh` and `jq` will do.
2. Run `scripts/release.sh <version> --github`.
3. Look at the [releases page](https://github.com/cdot65/scm-cli-rs/releases) without being signed in.

| Step | What happens | In a dry run |
|---|---|---|
| State of the repositories | GitHub has the same tag on the same commit as `origin`, and no release or draft for it. The login of `gh` can write | The same |
| Files of the release on Forgejo | Downloads them, not those on your disk. They have to be exactly the archives in `SHA256SUMS`, and fit it | The same |
| Release on GitHub | Makes a draft with these files and the text in `CHANGELOG.md`, downloads them again, compares every byte, and only then publishes it | Only says so |

It never changes a release that is there, and never replaces a file.

### Programs for another computer

An arm64 Linux program cannot run on x86_64, and no Linux program can run on a Mac. If `qemu-aarch64-static` is there, the script on Linux uses it. Otherwise it reads the architecture, the linking and the version from the file, and nobody has run the program: do that [before you tell others](#test-an-archive).

## When it stops

On the release Mac, `release-mac --status` shows a real run that failed, and `release-mac --log <run>` its last lines. The clone that this page calls your checkout is there in the folder of the run, and goes away with the next run, so there is no tag in it to delete. After cleaning up on Forgejo, run `release-mac --acknowledge <run>`.

The last lines say in which step it stopped, what is left, and how to go on. The script never deletes a release, and never moves or deletes a tag. The rule is: as long as the tag is not on `origin`, delete what is left and start again. Once it is there, the release is probably public, and the version is used up.

Look what is there:

```sh
git ls-remote origin refs/tags/v<version>
git tag --list v<version>
tea api 'repos/cdot.io/scm-cli-rs/releases?limit=50' | jq '.[] | {id, tag_name, draft, assets: [.assets[].name]}'
```

`tea api` succeeds also if Forgejo refuses. With `-i` it shows the HTTP status, so look at that.

### Nothing was uploaded

A check, the build, signing or packing failed. Correct the cause and run it again.

| Message | What to do |
|---|---|
| `has a local path in it` | Something put a path of your computer into the program. The message has the path. Find what brings it in, such as a new C dependency, and add it to the mapping in `build()`. Do not take the check out. If it is only `/<your user name>/`, it can also be a normal word in a URL |
| `the CI job … is 'pending'` | Wait. If it is `missing`, CI did not run for the push of this commit |
| `the keychain has no valid certificate` | Unlock the keychain, and compare the variable with `security find-identity -v -p codesigning` |
| `Apple did not accept the program` | Apple's log is above the message. If there is no submission, Apple's service or the login did not work: check it with `xcrun notarytool history` |

If Apple's service does not work and the release cannot wait, use `--linux-only`.

### A draft is left

An upload, or the push of the tag, failed. Delete the draft, on the website or with its ID, and the tag in your checkout if there is one. The status has to be 204.

```sh
tea api -i -X DELETE repos/cdot.io/scm-cli-rs/releases/<id>
git tag -d v<version>
```

First make sure that the tag is not on `origin`: if it is, the release may be public already, and [the next section](#the-tag-is-pushed) applies. Then run the script again.

### The tag is pushed

The release has all files, and it may be public already, because Forgejo publishes a draft when its tag arrives. Look at `draft` in the list above:

- `false`: it is published. Go on with [testing the archives](#test-an-archive).
- `true`: publish it. Open it on the website, edit it and publish it, or run the command below. The status has to be 200.

```sh
printf '{"draft": false}' | tea api -i -X PATCH -d @- repos/cdot.io/scm-cli-rs/releases/<id>
```

If the release is gone, do not build the same version again. Raise the version and make a new release.

### A draft is left on GitHub

`--github` stopped after it had begun to make the release there. Only people with write access see a draft. Look what is there:

```sh
gh api --paginate 'repos/cdot65/scm-cli-rs/releases?per_page=100' --jq '.[] | {id, tag_name, draft, assets: [.assets[].name]}'
```

If `draft` is `true`, delete it on the website, but not the tag, and run the script again. If it is `false`, it is public: compare its files with `SHA256SUMS`, and do not run the script again.

If the script says that GitHub does not have the tag, or another one, look at the mirror in the settings of the repository in Forgejo. Never push the tag by hand.

### A release is wrong

Never replace a file of a published release, and never move its tag: people may have it already, and the checksums would not fit. Say in the notes of the release what is wrong, and release the next version.

## Test an archive

Download the archive and `SHA256SUMS` into an empty folder. Use a computer or a user without tenants, or an empty home folder as here. `--version` and `--help` contact nobody.

```sh
sha256sum --check --ignore-missing SHA256SUMS      # on macOS: shasum -a 256 --check --ignore-missing SHA256SUMS
tar -xzf scm-cli-<version>-<target>.tar.gz
cd scm-cli-<version>-<target>
HOME=$(mktemp -d) ./scm --version
HOME=$(mktemp -d) ./scm --help
```

On Linux, also in containers without a network, one with glibc and one with musl:

```sh
for image in debian:stable-slim alpine; do
    podman run --rm --network none --volume "$PWD:/scm:ro" "docker.io/library/$image" /scm/scm --version
done
```

The arm64 program runs on an arm64 computer, or with `qemu-aarch64-static ./scm --version`.

On a Mac that did not build it, download with a browser, so that macOS checks the program when it starts for the first time. It needs the network for that, because a notarisation cannot be attached to a single program. It has to start without a warning. The signature:

```sh
codesign --verify --strict --verbose=2 scm
codesign --verify --strict -R=notarized --check-notarization scm
codesign --display --verbose=4 scm      # Authority is Developer ID Application, flags has runtime, Identifier is io.cdot.scm
```

`spctl --assess` is for apps, and does not say anything useful about a single program.

## After a release

1. Raise the version in `Cargo.toml` to the next one, such as `0.1.1`, run `cargo check`, and merge that as the next pull request. Otherwise a build from source calls itself like the release, and nobody can tell the two apart.
2. Put the new version into the pages that name the last one: `git grep -n -F <old version> -- README.md docs docs-site skills`.
3. Keep `target/release-archives/<version>` until the download is tested. `cargo clean` deletes it. On the release Mac it stays until the next run of this project.

## The same archives again

The same commit, packed on the same computer with the same tools, gives the same archives: order, owner, modes and times in them are fixed, and the time is that of the commit. On 2026-12-28 two builds from nothing on one Linux computer gave the same checksums for both Linux archives. Another `tar`, `gzip`, `zig` or operating system may give other bytes, so nobody should expect to get the published checksums from a build of their own. The signature of the macOS program has a time stamp, so that archive differs each time.
