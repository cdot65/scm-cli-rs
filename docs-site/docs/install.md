---
title: Install scm
description: How to download, check, install, upgrade and remove scm.
---

# Install scm

`scm` is an early preview. It comes as an archive, on the [releases page](https://github.com/cdot65/scm-cli-rs/releases) on GitHub. You can also [build it yourself](index.md#try-the-build). If no release is on that page yet, that is the only way.

This site describes the newest state of the source, which can be [ahead of the last release](index.md#status).

There is no package for npm, Homebrew or crates.io. A package with a similar name is not this program.

## Is there another scm already? {#another-scm}

Two other programs install a command `scm` too:

| Program | From | Its commands look like |
|---|---|---|
| prisma-airs-cli, up to 9.x | npm or Homebrew. It also installs `airs` | `scm runtime …`, `scm strata …` |
| `pan-scm-cli` | Python | `scm show …`, `scm set …` |

See which one runs before you install, and again after it:

```sh
type -a scm
scm --version
```

`type -a` shows every `scm` in your `PATH`, and the first one runs. `command -v scm` shows only that one.

This program answers `--version` with a bare number that starts with `0.`, such as `0.1.0`. Any other answer, such as `9.10.0`, is from another program.

If you have another one, do one of these:

- **Keep only one.** Remove the other with the package manager that installed it. Your scripts for it will then stop, because the commands are different: [Moving to scm](migration.md) has the new forms. Copy its tenants [as described there](migration.md#registered-tenants).
- **Keep both.** Put this one in a folder of its own that is not in `PATH`, and start it with its whole path, such as `~/scm-preview/scm --version`. Never put it over the file of the other: a package manager can write that again.

## Choose the archive

| Your computer | `uname -sm` prints | Target |
|---|---|---|
| Linux, Intel or AMD | `Linux x86_64` | `x86_64-unknown-linux-musl` |
| Linux, ARM | `Linux aarch64` | `aarch64-unknown-linux-musl` |
| Mac with Apple Silicon | `Darwin arm64` | `aarch64-apple-darwin` |

The archive is `scm-cli-<version>-<target>.tar.gz`.

- **Linux:** the program needs no other library, so the distribution does not matter. It does need the root certificates of the system, often the package `ca-certificates`.
- **macOS:** the program is signed and notarised. If a release has no archive for macOS, it has no program for it. Do not start one from somewhere else that is not signed.
- **Not there:** Macs with Intel, and Windows.

## Download and check it

Open the release, and download two files into the same folder: the archive and `SHA256SUMS`. Then, in that folder, name the archive that you have:

```sh
name=scm-cli-0.1.0-x86_64-unknown-linux-musl
```

Linux:

```sh
grep "$name.tar.gz" SHA256SUMS | sha256sum -c
```

macOS:

```sh
grep "$name.tar.gz" SHA256SUMS | shasum -a 256 -c
```

The answer has to be the name of the archive and `OK`. Otherwise do not use the file, and download both again. This finds a broken download. It cannot show who made the archive, because both files come from the same page.

If on a Mac there is only a `.tar` file or a folder, Safari has probably unpacked the archive. The check then says that the file is missing. Turn off "Open 'safe' files after downloading" in the settings of Safari, or use another browser, and download the archive again.

## Unpack and install it

If [another `scm`](#another-scm) is in `~/.local/bin` already, these commands write over it. Then take another folder.

```sh
tar -xzf "$name.tar.gz"
mkdir -p ~/.local/bin
install -m 755 "$name/scm" ~/.local/bin/scm
```

The archive has one folder with these files:

| File | What it is |
|---|---|
| `scm` | The program. It is all that you need to run |
| `README.md` | What it is, and what nobody has tried |
| `LICENSE`, `NOTICE` | The licence of `scm`, Apache-2.0, and its notices |
| `THIRD-PARTY-LICENSES.txt` | The licences of everything else that is in the program |

Now see whether the shell finds it:

```sh
command -v scm
scm --version
```

| What you see | What to do |
|---|---|
| `command not found` | `~/.local/bin` is not in your `PATH`, as on most Macs. Add `export PATH="$HOME/.local/bin:$PATH"` to the file that your shell reads at the start, such as `~/.zshrc` or `~/.bashrc`, and open a new terminal |
| Another path, or another version | [Another `scm`](#another-scm) comes first in `PATH` |
| The right path, but the old version | The shell remembers the old place. Run `hash -r`, or open a new terminal |
| macOS refuses to start it | Do not go around that check. Look whether `SHA256SUMS` fits, and [report it](contributing.md#report-a-problem) |

## First steps

You need the ID of the tenant service group (TSG), and the client ID and client secret of a service account. Take a test tenant.

```sh
scm tenant add lab --tsg-id 1234567890 --client-id example@1234567890.iam.panserviceaccount.com
scm doctor
```

`scm` asks for the client secret and does not show it. `scm doctor` changes nothing. All five checks have to be `ok`. Before you have registered a tenant, it fails at `configuration`, and that is no fault of the installation. [Check your setup](doctor.md) says what each failure means.

Then read something, such as the folders of your tenant:

```sh
scm firewalls setup folders list
```

:::warning[Before you change something]

`scm` was tried with only one real tenant, and [parts of it with none](https://github.com/cdot65/scm-cli-rs#never-tried-with-a-real-tenant). Run each change with `--dry-run` first. Nothing can undo a [push](shared-configuration.md#push-the-changes) or `scm browser publish`.

:::

## Upgrade

`scm` does not look for a new version. Look at the releases page, read the [changelog](https://github.com/cdot65/scm-cli-rs/blob/main/CHANGELOG.md), and install the new archive as you did the first one. It takes the place of the old program. Your registered tenants stay.

To go back, install the old archive again. An older `scm` refuses the file of a tenant that has a setting it does not know, and names the file and the settings that it knows.

## Remove

```sh
rm ~/.local/bin/scm
```

`scm` has no other files, but for two folders that it makes when it needs them. They stay until you delete them:

| Folder | What is in it |
|---|---|
| `~/.config/scm-cli`, or `scm-cli` in `$XDG_CONFIG_HOME` | Your registered tenants, **with their secrets as plain text** |
| `~/.local/state/scm-cli`, or `scm-cli` in `$XDG_STATE_HOME` | The traces that `--debug` wrote, and what [`scan-batches resume`](runtime.md#go-on-after-an-interruption) needs for a batch that is not finished |

If you no longer use `scm`, delete both, but first finish the scan batches whose results you want: nothing else knows which prompts were sent. Nothing can bring the secrets back, so look first whether you have them somewhere else. This changes nothing in the cloud: a service account that nobody needs any more has to be removed there.

Files that you wrote yourself, with `--to-file`, `--secret-output` or a redirect, are where you put them. They can have secrets or private data in them.
