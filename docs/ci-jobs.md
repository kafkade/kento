# Which CI jobs run, and when

`.github/workflows/ci.yml` runs on pull requests, merges, every night, and by hand. The jobs that
need a Mac are slow and GitHub is often short of Macs, so they run only when they can tell something
new.

| When | Rust on Linux and Windows | Rust tests on macOS | Apple app (*Build & test*) |
| --- | --- | --- | --- |
| Pull request that changes only the app (`apps/ios`) | No | No | Yes |
| Pull request that changes a crate the app contains | Yes | Yes | Yes |
| Pull request that changes another alpha crate | Yes | Yes | No |
| Merge to `main` | Yes | No | No |
| Every night, if `main` changed | Yes | Yes | Yes |
| By hand | Yes | Yes | Yes |

*Build & test* builds `KentoFFI.xcframework`, runs the KentoKit Swift tests
(`swift test --package-path apps/ios/KentoKit`), and builds the app with its share extension for the
iOS Simulator and for macOS. The Mac build is signed ad hoc, without the App Group, until signing
lands (#248). The UI checks don't run in CI (`apps/ios/README.md`).

The app contains every crate that `cargo tree -p kento-uniffi` lists, and the app icon in
`brand/assets/app-icon/`. When that changes, update the `ios` filter and the framework's cache key
in `ci.yml`.

The *Check* job also runs the licence and source check (`deny.toml`) on what the app ships:
`kento-uniffi` for the targets `scripts/build-ios.sh` builds. A change to either file runs the Rust
jobs.

*Detect changes* runs on every event and also checks `brand/` against `brand/SHA256SUMS`, so a
hand-edited brand file fails `CI`.

*Build & test* isn't a merge gate: a failure shows on the pull request but doesn't block it, and
auto-merge doesn't wait for it. A failure at night opens an issue. A path that isn't on any list runs no job except the Markdown lint, so add new folders to the
filters in `ci.yml` when a build or test reads them.

## Run everything on a branch

```sh
gh workflow run ci.yml --ref <branch>
```

## Before a release

A full run must have passed on the exact commit being released. Start it by hand on that commit's
branch or tag, or find the run that already covered it:

```sh
gh run list --workflow ci.yml --commit <sha> --status success
```

It has to be a `schedule` or `workflow_dispatch` run. A `push` run leaves out the jobs that need a Mac.

## When the nightly run fails

It opens an issue named *Nightly CI failed on main*, adds a comment for each night that still
fails, and closes the issue when a run passes. The nightly run always uses GitHub's runners.

When GitHub has no Mac free, a job is cancelled after about 15 minutes. `ci-retry.yml` reruns such
jobs, up to twice, on pull requests as well; it never reruns a real failure.

## What makes them faster

- **`KentoFFI.xcframework` is reused** when its crates, build script, Rust, and Xcode haven't
  changed. Building it takes over 6 minutes, most of the job. The nightly run stores one for `main`;
  a pull request also keeps its own.
- **Only runs on `main` save the Rust build caches**, and pull requests read them. GitHub keeps
  10 GB per repository, which the copies saved by each pull request used to fill.

## Why merging doesn't use a Mac again

The branch rules require a pull request to be up to date with `main` before it merges, so a merge
leaves `main` with exactly the files that were tested. If that rule is ever dropped (*Require
branches to be up to date*, in `kafkade/github-infra`), turn it back on for pushes: `on_a_mac` in
*Decide which jobs run*, in `ci.yml`.
