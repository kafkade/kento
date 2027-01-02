# AGENTS.md — guidance for coding agents working on kento

This file is the single source of agent instructions for this repository (GitHub Copilot,
Claude Code, Codex, Gemini, and other tools read `AGENTS.md`). Keep it accurate; update it in
the same PR as any change it describes.

## Project overview

**kento** (formerly *pergamon*) is a private, local-first reading system that replaces four
separate tools: an RSS reader, a read-later service, a bookmark manager, and a highlight
retention engine with spaced repetition. It is for readers who have outgrown Inoreader,
Readwise Reader, Readwise, Raindrop.io, and Pocket, and want to own their data.

The product name is always lowercase: **kento**, including at the start of a sentence and in
the app's display name, following the kafkade app system.

**Rename status.** The product was renamed from *pergamon* in
[ADR-034](docs/adr/034-iphone-mac-first-product-direction.md), and the code followed in #260:
crates, CLI binary, Swift package, file formats, paths, and the GitHub repository
(`kafkade/kento`) all say kento. One pergamon name remains on purpose: the Apple bundle
identifiers and App Group (`dev.pergamon.*`, replaced with signing in #248,
`docs/release-alpha.md` R-14). Historical CHANGELOG entries and ADR-034 keep the old name.
Never create a new repository named `pergamon`: it would break GitHub's redirect from the old
URLs.

## Current scope: iPhone + Mac alpha

The product is **iPhone + Mac first**. The scope, requirement IDs (`R-xx` / `N-xx`), stages, and
release gate live in [`docs/release-alpha.md`](docs/release-alpha.md), tracked by the GitHub
milestone *Alpha — kento iPhone + Mac (personal)*. The order of work is the roadmap issue #263
(*Roadmap: kento iPhone + Mac alpha*): work it top to bottom, keep its list and sub-issues in that
order as issues open and close, and put a session's handoff issue first. The decision record is
[ADR-034](docs/adr/034-iphone-mac-first-product-direction.md).

Where `docs/roadmap.md` or older ADRs disagree with `docs/release-alpha.md` on scope or platform
priority, **`docs/release-alpha.md` wins**. Reference requirement IDs in issues, PRs, and tests.

| Area | Status during the alpha |
| --- | --- |
| Apple app (`apps/ios`, becoming one multiplatform iPhone + Mac target) | **Active** — the product |
| Core crates used by the app: `kento-core`, `-storage`, `-feed`, `-extract`, `-import`, `-export`, `-crypto`, `-keystore`, `-sync`, `-uniffi` | **Active** |
| `kento-cli` (incl. TUI) | **Developer tool**: kept building, not released, never pointed at the app's live library |
| `kento-server` (web UI), `kento-sync-server` (relay), managed hosting | **Dormant** |
| `apps/obsidian-plugin` | **Dormant** |
| Browser extension, AI, email digest (Phase 8 moonshots) | **Dormant** |
| `.github/dormant-workflows/` (`release.yml`, `docker.yml`) | **Dormant**: GitHub cannot run workflows from this folder |

Dormant code stays in the repository but is out of the alpha's scope and out of CI: the Rust
crates are not in the workspace's `default-members`, and CI doesn't build or test them, so
they may drift. Don't add features to it, and don't let alpha work depend on it. Reviving a
dormant area needs an owner decision recorded in an ADR, plus a local `cargo test -p …` to
bring it back to green.

## Architecture

### Monorepo layout

- `crates/kento-core/` — Domain model (documents, feeds, collections, tags, highlights,
  review cards), content type taxonomy, triage state machine, FSRS-5 engine. **No I/O, no
  networking**: pure computation only.
- `crates/kento-storage/` — SQLite + FTS5, embedded migrations, CRUD, transaction API,
  content-addressed blob store.
- `crates/kento-feed/` — RSS/Atom/JSON Feed parsing (feed-rs), OPML import/export, discovery.
- `crates/kento-extract/` — Article extraction (readability), HTML sanitization (ammonia),
  metadata, PDF text, URL canonicalization.
- `crates/kento-import/` — Importers: Raindrop.io (CSV), Pocket (HTML), Kindle (My
  Clippings.txt), Readwise (CSV). OPML lives in `kento-feed`.
- `crates/kento-export/` — Exporters: OPML, JSON, CSV, Markdown, Obsidian-compatible notes,
  full backup.
- `crates/kento-crypto/` — Client E2EE (ADR-024 key hierarchy, device keys, attestations,
  epoch rotation, recovery). Zero I/O.
- `crates/kento-keystore/` — Encrypted-file key store (Argon2id) plus optional `keyring`.
- `crates/kento-sync/` — Client sync engine: wire protocol (ADR-022), conflict policy
  (ADR-023), `Transport` trait, onboarding, scheduler. The relay `HttpRelay` sits behind the
  `http` feature.
- `crates/kento-uniffi/` — UniFFI facade consumed by the Apple app through `KentoKit`
  (ADR-019).
- `crates/kento-cli/` — CLI binary (clap) and TUI (ratatui). Developer tool.
- `crates/kento-server/` — Axum web server. Dormant.
- `crates/kento-sync-server/` — Blind sync relay. Dormant.
- `apps/ios/` — SwiftUI app for iPhone and Mac (one target: shared code in `Kento/Shared`,
  each platform's own layout in `Kento/iOS` and `Kento/macOS`), `KentoKit` Swift package,
  share extension; Xcode project generated by XcodeGen from `project.yml`. See
  [`apps/ios/README.md`](apps/ios/README.md).
- `apps/obsidian-plugin/` — Obsidian plugin (TypeScript). Dormant.

### Key design constraints

1. **`kento-core` has zero I/O.** No `reqwest`, file system, or platform APIs. I/O lives in
   the storage crate and the platform edges.
2. **Network ownership** (ADR-007 as amended by ADR-034). In the active product, HTTP happens
   only at the edges: the CLI, and the Apple facade (`kento-uniffi`) on behalf of the app.
   The dormant server crates keep the network code they already have. Feed parsing and article
   extraction stay in Rust and work on bytes. The share extension never touches the network or
   the database (ADR-021).
3. **Rust is the core; Swift is UI and platform glue** (Keychain, CloudKit, file pickers,
   share sheet). Domain rules, import, export, crypto, and sync reconciliation stay in Rust.
4. **Unified content model.** Every saved thing is a `document` with a `content_type`
   discriminator. Content type is a filter, not a silo (ADR-002, ADR-010).
5. **Local-first.** The on-device SQLite database is canonical. Every journey except fetching
   feeds/pages and sync works offline, with no account. Sync is opt-in.
6. **Reader mode stores both forms**: the raw HTML snapshot and the normalized extracted text.
7. **Spaced repetition is core.** Highlights and notes can become FSRS review cards.

### Content model

```text
document (stable identity)
├── source_subscription (optional feed/newsletter link)
├── raw_blob (HTML snapshot, PDF, email)
├── extracted_content (normalized text, structure)
├── annotations[] (highlights, notes)
└── review_cards[] (FSRS-scheduled cards derived from annotations)
```

Collections and tags organize documents. Triage moves documents through
`inbox → later/reference → reading → archived/discarded`.

## Conventions

- **Errors:** `thiserror` in library crates; `anyhow` only in binaries (`kento-cli`,
  servers), with `anyhow::Context`. No panics across the FFI boundary (ADR-019).
- **Licensing:** AGPL-3.0-only for all of kento, with the names policy in
  [`TRADEMARKS.md`](TRADEMARKS.md) (ADR-008, superseded by
  [kafkade's licensing decision](https://github.com/kafkade/kafkade-core/blob/main/docs/licensing.md)).
  Outside code isn't accepted for now; list material from elsewhere in
  [`THIRD_PARTY.md`](THIRD_PARTY.md). Rust dependencies the app ships must pass `deny.toml`; a
  Swift or binary dependency, or a new MPL-2.0 crate, needs its licence checked by hand.
- **Apple app:** the Xcode project is generated; edit `apps/ios/project.yml`, never a committed
  `.xcodeproj`. Swift calls the core only through `KentoKit`; no hand-written FFI glue. iPhone
  and Mac have their own layout, capabilities, and design: put a view in `Kento/Shared` only
  when it suits both, and each platform's own in `Kento/iOS` or `Kento/macOS`; no UIKit-only
  or AppKit-only APIs in `Kento/Shared` (R-13).
- **Naming:** the product name is lowercase in prose, UI, and docs.
- **PR titles:** conventional commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`,
  `chore:`), with a component scope when useful: `feat(ios): add feed refresh`.
- **Changelog:** add user-facing entries under `## [Unreleased]` in `CHANGELOG.md`; see
  [Specs and releases](#specs-and-releases).

## Build and test

```sh
# Plain cargo commands cover only the alpha crates (`default-members` in Cargo.toml)
cargo build
cargo test --all-features
cargo test -p kento-core                  # one crate
cargo test -p kento-core test_name        # one test
cargo clippy --all-features --all-targets -- -D warnings
cargo fmt --all --check

# Developer CLI and dormant server crates (not built in CI; run before reviving)
cargo test -p kento-cli -p kento-server -p kento-sync-server --all-features
npx markdownlint-cli2@0.24.2 "**/*.md"    # docs (version bundled by CI's action)

# Apple app
./scripts/build-ios.sh                    # XCFramework + Swift bindings
(cd apps/ios/KentoKit && swift test)      # Swift package tests on the host
(cd apps/ios && xcodegen generate)        # then build the Kento scheme with xcodebuild
./scripts/smoke-macos.sh                  # fast binding smoke test
./scripts/ui-checks.sh                    # UI checks on the "kento restore checks" Simulator (not in CI)
```

## CI and branch protection

Branch protection is managed in Terraform in `kafkade/github-infra` (`repos/kento/main.tf`).
The only required check is the aggregate **`CI`** job in `.github/workflows/ci.yml`; its child
jobs can change freely as long as they stay in its `needs`. The Rust jobs cover only the alpha
crates; CI doesn't build the CLI or the dormant server crates. Renaming `CI`, or requiring
another check, needs a matching github-infra change, or every PR stays blocked. *Build & test*
(the Apple app) is in the same workflow but not in `CI`'s `needs`, so it doesn't block. `CI` fails
closed: a job may be skipped only when its own output of `changes` is `false`.

The jobs that need a Mac run on pull requests, nightly, and by hand, not on pushes to `main`: the
branch rules require pull requests to be up to date, so a merge has been tested already. A full run
must have passed on a release commit: see [`docs/ci-jobs.md`](docs/ci-jobs.md). `ci-retry.yml` (not a
required check) reruns jobs that never got a Mac. Workflows in
`.github/dormant-workflows/` never run. Always flag CI changes that touch merge gates.

When hosted macOS runners are short of capacity, the macOS jobs can run on the maintainer's Mac
(repository variable `MACOS_RUNNER`; never for forks): see
[`docs/ci-self-hosted-mac.md`](docs/ci-self-hosted-mac.md).

Spec Kit paths (`specs/`, `.specify/`, `.claude/`) are documentation-only: they trigger no Rust
or Apple jobs. Markdown lint covers authored specs in `specs/` but ignores the generated
`.specify/` and `.claude/` (`.markdownlint-cli2.jsonc`).

## Git Policy

**Agents never create a commit; the maintainer makes every one.** Within that rule, agents may:

- read Git state, and `git fetch`;
- stage with `git add`;
- create and switch branches with `git switch`, `/speckit-specify`, and
  `/speckit-kafkade-switch`;
- `git stash push` with a message, and `git stash pop` or `git stash apply`;
- update with `git pull --ff-only`;
- push a feature branch the maintainer has committed to, with `git push -u origin <branch>` the
  first time.

Agents never commit or amend, merge, rebase, cherry-pick, revert, reset, restore or check out
files over changes, clean, tag, drop or clear stashes, delete branches, force-push, or push the
default branch. They don't create or change pull requests, issues, or milestones unless the
maintainer asks.

After each change, stage it and propose a commit as `/speckit-git-commit` describes: show the
staged files and a ready `git commit -m '…'` command with a message in this repository's commit
style (see [Conventions](#conventions)), then stop. The maintainer reviews, edits, and runs it.

## ADRs

Architecture Decision Records live in [`docs/adr/`](docs/adr/README.md). Read the relevant ones
before changing an area:

| Area | ADRs |
| --- | --- |
| Product direction and alpha scope | **034** (iPhone + Mac first) |
| Core model and storage | 001 zero-I/O core, 002 content taxonomy, 006 schema + FTS5, 010 bookmark vs article, 035 atomic restore and undo |
| Content | 003 feed parsing, 004 extraction, 005 FSRS, 037 feed fetching in the app |
| Platforms | 007 platform boundaries (amended by 034), 019 UniFFI boundary, 020 mobile storage (amended by 035), 021 share extension |
| Vault format: encryption at rest, backups, keys, sync record | **036** (adopts the shared [kafkade vault format](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md); amends 022, 024, 030, 034, and spec 001 D1) |
| Sync | 022 protocol and envelope, 024 device onboarding and keys, 025 background scheduling, 030 trust hardening (amended by 034 for the CloudKit transport, and by 036 for the Apple app); 023 conflict policy (retained) |
| CLI | 009 CLI/TUI (amended by 034: no longer the primary surface) |
| Dormant for the alpha | 016 web + WASM, 017 web auth, 018 Docker, 026 sync server deployment, 027 browser extension, 028 AI boundary, 029 server auth, 031 relay concurrency |
| Licensing | 008 (superseded: AGPL-3.0-only for everything) |

ADR numbers 032 and 033 are reserved by open issues (#190, #191).

## Spec-Driven Workflow

This repository uses [Spec Kit](https://github.com/github/spec-kit) v1.5.0 with the kafkade
preset (`presets/kafkade` in `kafkade/agentkit`). `.specify/memory/constitution.md` points back
to this file; this file stays authoritative. The Claude integration's skills in
`.claude/skills/` serve both Claude Code and Copilot CLI; `CLAUDE.md` only imports this file.

Choose the lightest layer that is safe:

1. **Release contract:** requirement IDs (`R-xx`, `N-xx`) in `docs/release-alpha.md`. Scope
   changes need maintainer approval.
2. **Issue:** the default for one PR-sized change, with scope, requirement IDs, and acceptance
   criteria.
3. **Spec Kit feature** in `specs/NNN-short-name/`, created with `/speckit-specify`,
   `/speckit-plan`, `/speckit-tasks`, and `/speckit-implement`. Required when a change touches
   persisted data, migrations, or file formats; encryption, keys, backup, recovery, or sync;
   the UniFFI surface (`kento-uniffi` / `KentoKit`); adds a user journey; spans several PRs; or
   has open decisions with real trade-offs. The issue forms' "Needs a spec?" checkboxes list
   these triggers; any tick means a spec, and triage adds the `spec` label.
4. **ADR** in `docs/adr/` for lasting trade-offs found while planning; `Proposed` until the
   maintainer accepts it.

Run one Spec Kit command per maintainer request, then stop. The maintainer accepts the spec
before planning and the plan before tasks, and separately authorizes implementation. Record an
approval in an artifact's Approval table only when the maintainer states it. Optional
`/speckit-clarify`, `/speckit-analyze`, and `/speckit-checklist` runs do not replace approval.

Each Spec Kit feature lives on its own branch. `/speckit-specify` creates it through Spec Kit's
Git extension, from the default branch, with the same `NNN-short-name` as its spec directory.
Use `/speckit-kafkade-switch` to move between features: it stashes unfinished work under the
branch's name, switches, fast-forwards, restores that branch's stash, and points
`.specify/feature.json`, which Git ignores, at the branch's spec. The preset replaces the
extension's auto-commit with `/speckit-git-commit`, which stages the work and proposes a commit
without making it (see [Git Policy](#git-policy)). Do not edit generated files under `.specify/`
or `.claude/skills/` by hand; change the preset in agentkit and update it with
`specify preset update`. Spec Kit's scripts need a Python with PyYAML: if a command reports that
PyYAML is required, set `SPECKIT_PYTHON_EXECUTABLE` as the preset README describes rather than
installing packages into the system Python.

## Specs and releases

A spec is not a release. Specs and issues add user-facing entries under `## [Unreleased]` in
`CHANGELOG.md` as they merge; tooling and internal changes need none. The maintainer cuts a
release when a coherent set is ready (a stage in `docs/release-alpha.md`, or a build worth
installing); the alpha ships only when its "Release is ready when" gate passes. The release
workflow is dormant (`.github/dormant-workflows/release.yml`). Choose the bump from what
accumulated:

- Before 1.0: features or incompatible changes bump the minor version; fixes-only releases
  bump the patch.
- From 1.0: Semantic Versioning, with incompatible changes as major.

Release notes name the specs they include and call out persisted format changes that older
builds can't read. Persisted formats keep their own version numbers, independent of the app
version: the SQLite schema (`crates/kento-storage/migrations/`), the backup archive and its
encrypted envelope (`crates/kento-storage/src/backup.rs`), the JSON and Markdown export
`schema_version` ([`docs/export-format.md`](docs/export-format.md)), and the sync wire
`PROTOCOL_VERSION` (`crates/kento-sync/src/wire.rs`, ADR-022; relay deployment in
[`docs/sync-server.md`](docs/sync-server.md)).

## What exists today

The [CHANGELOG](CHANGELOG.md) is the detailed record. In short:

- **Core and storage:** unified content model, SQLite + FTS5 with embedded migrations, CRUD, faceted
  search, collections and tags, highlights and notes, FSRS-5 review cards and logs, duplicate
  detection and merge, link health, full backup and restore.
- **Ingestion:** RSS/Atom/JSON Feed with conditional GET and health tracking; feed discovery
  from a web page (`kento-feed`); OPML; article, metadata, and PDF extraction; importers for
  Raindrop, Pocket, Kindle, Readwise.
- **Apple app (`apps/ios`, iPhone and Mac):** on-device SQLite library; inbox triage; offline
  reader; highlights and notes; review queue; faceted search; tags and collections; feeds
  (subscribe by feed or site address, refresh on launch, foreground, pull and ⌘R, iPhone
  background refresh, health, unsubscribe; spec 002); backup export (optionally
  passphrase-protected), safe restore with a preview and one-step undo, OPML and JSON export;
  share extension that stages captures for the app to ingest; the app icon
  (`brand/assets/app-icon/kento.icon`). The Mac app has a first, plain sidebar layout and a
  Settings window. Not yet: signing and the kento identity, the Mac design and keyboard
  shortcuts, fetching and extracting saved URLs, importers, sync UI. See
  `docs/release-alpha.md` for the plan.
- **Sync (built CLI-first, relay transport):** E2EE crypto, wire protocol, conflict policy,
  onboarding, recovery, scheduler, and the relay. The alpha replaces the relay with a
  CloudKit transport (ADR-034).
- **Developer tool and dormant surfaces:** the CLI and TUI cover every feature above; the web
  server, relay, Docker images, and Obsidian plugin exist but are dormant.

## Reference documents

- Alpha scope and release gate: [`docs/release-alpha.md`](docs/release-alpha.md)
- Product direction: [ADR-034](docs/adr/034-iphone-mac-first-product-direction.md)
- Long-term vision and history: [`docs/roadmap.md`](docs/roadmap.md)
- ADR index: [`docs/adr/README.md`](docs/adr/README.md)
- Spec Kit constitution: [`.specify/memory/constitution.md`](.specify/memory/constitution.md);
  features in `specs/`
- Apple app: [`apps/ios/README.md`](apps/ios/README.md)
- Brand (mark, app icons, lockups): [`brand/brand-guidelines.md`](brand/brand-guidelines.md).
  The files in `brand/` are generated upstream in kafkade's private brand repository and
  copied in: never edit them here. CI checks them against `brand/SHA256SUMS`. To change the
  mark or an icon, ask the maintainer.
