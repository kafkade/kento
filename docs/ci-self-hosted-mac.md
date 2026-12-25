# CI on a self-hosted Mac (temporary)

When GitHub's hosted macOS runners are short of capacity, the macOS jobs can run on the
maintainer's own Mac instead. It's a switch, not a second CI: the jobs, their names, and the
required `CI` check stay the same, so branch protection (`kafkade/github-infra`) needs no
change.

| Workflow | Job | Hosted runner |
| --- | --- | --- |
| `ci.yml` | Test (macos-latest) | `macos-latest` |
| `ci.yml` | Build & test (not a required check) | `macos-26` |

## How the switch works

- The repository variable `MACOS_RUNNER` holds the runner's labels as a JSON list. When it's
  unset, the macOS jobs run on GitHub's images. The choice is made once per run (*Detect changes*)
  and logged as a notice.
- **A fork's pull request always runs on GitHub's runners.** The repository is public, and a
  self-hosted runner runs a pull request's code as the maintainer's user. Only pull requests
  from this repository's own branches and runs started by hand go to the Mac.
- **The nightly run always uses GitHub's runners**, and a merge to `main` runs no macOS job
  ([which jobs run when](ci-jobs.md)).
- The Rust build cache is skipped on the Mac: it would prune the runner's cargo registry and
  upload its builds for GitHub's runners to restore. `KentoFFI.xcframework` is still reused when
  nothing in it changed; its cache is kept apart by Xcode version.
- The Swift cache is skipped too. It saves all of
  `~/Library/Developer/Xcode/DerivedData`, which on the Mac holds every project built there, to
  a public repository's cache.

## Set up the runner (once)

1. Require approval for every outside contributor's workflow runs, a second guard behind the
   fork check:

   ```sh
   gh api -X PUT repos/kafkade/kento/actions/permissions/fork-pr-contributor-approval \
     -f approval_policy=all_external_contributors
   ```

2. Download the runner into a folder of its own, with the commands from *Settings → Actions →
   Runners → New self-hosted runner* (macOS, ARM64), then register it as `kento-mac`:

   ```sh
   ./config.sh --url https://github.com/kafkade/kento --name kento-mac --labels kento-mac \
     --work _work --unattended \
     --token "$(gh api -X POST repos/kafkade/kento/actions/runners/registration-token -q .token)"
   ```

3. Give it its own Rust setup, so jobs don't install into `~/.cargo` and `~/.rustup`. In the
   runner folder's `.env`, with absolute paths (`~` isn't expanded):

   ```text
   CARGO_HOME=<runner folder>/_rust/cargo
   RUSTUP_HOME=<runner folder>/_rust/rustup
   ```

## Turn it on

```sh
./svc.sh install && ./svc.sh start      # in the runner folder, while logged in
gh variable set MACOS_RUNNER -R kafkade/kento --body '["self-hosted", "macOS", "ARM64", "kento-mac"]'
```

Set `MACOS_RUNNER` last, once the runner shows as online: from then on new runs wait for it.
Jobs already queued for a hosted runner stay there; push a commit to choose again.

## Turn it off

```sh
gh variable delete MACOS_RUNNER -R kafkade/kento
./svc.sh stop                           # in the runner folder, once it's idle
```

## While it's on

- One runner runs one job at a time, so the macOS jobs run one after another.
- The Mac uses the Xcode it has, which can be newer than the hosted image's. Note it in the pull
  request when a failure happens on only one of them.
