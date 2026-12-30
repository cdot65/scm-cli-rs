# The macOS build host

The `macos` job in [ci.yml](../.forgejo/workflows/ci.yml) runs on one Apple Silicon Mac that belongs to the maintainer. [setup-macos-runner.sh](../scripts/ci/setup-macos-runner.sh) turns a Mac into such a host, updates it, and removes everything again with `--uninstall`.

## What is on it

| What | Where |
|---|---|
| `forgejo-runner` and Node.js, pinned to versions and checksums, owned by root | `/opt/scm-ci-runner` |
| The runner's registration, which jobs can read but not change | `/opt/scm-ci-runner/config.yaml` |
| The service, started with the Mac | `/Library/LaunchDaemons/io.cdot.scm-ci-runner.plist` |
| The runner's log, emptied each time the setup script runs | `/Library/Logs/io.cdot.scm-ci-runner.log` |
| The user `scm-ci` and the folders of its jobs | `/Users/scm-ci` |

It takes one job at a time, with the label `macos-arm64`. Jobs find Node.js, `/usr/bin` and `/bin` in `PATH`, bash 3.2, and Apple's command line tools. There is no Homebrew. A job installs its own Rust into its own folder.

## Isolation

There is no container and no virtual machine. What protects the Mac is the user the jobs run as: `scm-ci` is not an administrator, has no password, and is in no group that can open other people's home folders. The setup script checks that and refuses to start the runner otherwise.

This is what it does not protect:

- **Jobs from each other.** They all run as `scm-ci`, and its home folder stays. A job can change what a later one finds there. It can also leave a process running that the runner does not end, and that process can watch or change later jobs.
- **The runner's token.** A job can read it, so the runner is registered for this repository only.
- **What every user of the Mac may read,** such as installed programs, and the network the Mac is on.

So:

- Never put signing keys, notarisation credentials, tenant credentials or other secrets on this host where `scm-ci` can read them, and never give the `macos` job a secret. Do not sign or publish what it builds.
- The same Mac may also [make releases](RELEASING.md#the-release-mac), as a third user whose home folder `scm-ci` cannot open. Check that again after changing either user: `sudo -u scm-ci ls <its home folder>` has to be refused.
- Run the workflow of a pull request from someone outside the project only after reading it, the scripts and the build scripts of new dependencies.
- After a job you do not trust, run the setup script with `--uninstall`, delete the runner in Forgejo, and set it up again. Deleting it in Forgejo matters because the job may have copied the token.

`--uninstall` ends every process of `scm-ci` and removes its crontab, its home folder and its files in the shared temporary folders and `/Users/Shared` before it removes the user, because the next `scm-ci` normally gets the same user ID. It stops with an error if a process does not end. Updating with the setup script ends the processes and removes the crontab too, but keeps the home folder, so it is not enough after such a job.

Root must never change an owner or a mode inside `/Users/scm-ci`: a job can put a link to any other place there. The setup script does that work as `scm-ci`.

## What jobs leave behind

The runner gives each job a folder with a random name in `/Users/scm-ci/work`, with the checkout, `target`, Rust and temporary files in it, and deletes it when the job ends. If the Mac crashes during a job, the folder stays; [prepare-macos.sh](../scripts/ci/prepare-macos.sh) removes such folders in a later job, once they are two days old. The runner also keeps one copy of each version of an action that a workflow used, which is small.
