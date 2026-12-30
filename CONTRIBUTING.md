# Contributing to kento

Thank you for your interest in contributing to kento! This document covers how to
build the project, our development workflow, and contribution requirements.

**Outside code isn't accepted for now.** kento is licensed under AGPL-3.0-only, and there
isn't yet a rule for taking in code from others that can ship in the App Store
([kafkade's licensing decision](https://github.com/kafkade/kafkade-core/blob/main/docs/licensing.md)). Bug reports and feature ideas are welcome.

## Code of Conduct

This project follows the [Contributor Covenant Code of Conduct](CODE_OF_CONDUCT.md). Please be respectful and constructive in all interactions.

## Prerequisites

- **Rust stable** — install via [rustup](https://rustup.rs/).
- **cargo-deny** (optional, runs in CI) — install with `cargo install cargo-deny` or download a prebuilt binary from the [cargo-deny releases](https://github.com/EmbarkStudios/cargo-deny/releases) page.

## Building from Source

```sh
# Clone the repository
git clone https://github.com/kafkade/kento.git
cd kento

# Build the alpha crates (the workspace's default-members)
cargo build

# Build every crate, including the dormant server crates
cargo build --workspace

# Build the CLI
cargo build -p kento-cli
```

## Running Tests

```sh
# Run the alpha crates' tests (what the CI gate runs)
cargo test --all-features

# Run the developer CLI and dormant server crates' tests (not run in CI)
cargo test -p kento-cli -p kento-server -p kento-sync-server --all-features

# Run tests for a specific crate
cargo test -p kento-core

# Run a single test by name
cargo test -p kento-core test_name

# Run tests for a specific module
cargo test -p kento-core feeds::
```

## Code Quality

All code must pass these checks before merging:

```sh
# Formatting (rustfmt)
cargo fmt --all --check
# Fix formatting issues:
cargo fmt --all

# Linting (clippy)
cargo clippy --all-features --all-targets -- -D warnings

# Run the test suite
cargo test --all-features

# All checks run in CI on every pull request
```

## Development Workflow

1. **Fork and clone** the repository.
2. **Create a feature branch** from `main`:

   ```sh
   git checkout -b feat/my-feature
   ```

3. **Make your changes** and ensure all checks pass.
4. **Sign off your commits** (DCO requirement — see below):

   ```sh
   git commit -s -m "feat: add my feature"
   ```

5. **Open a pull request** against `main`.

### Issues, specs, and ADRs

Most changes need only an issue that cites the requirement IDs in
[`docs/release-alpha.md`](docs/release-alpha.md). Changes that touch persisted data or
formats, encryption, backup, recovery, or sync, the UniFFI surface, or a new user journey, or
that span several PRs, get a [Spec Kit](https://github.com/github/spec-kit) feature in
`specs/NNN-short-name/` first; lasting trade-offs become an ADR in `docs/adr/`. See
"Spec-Driven Workflow" in [`AGENTS.md`](AGENTS.md).

### Commit Messages

We follow [Conventional Commits](https://www.conventionalcommits.org/):

- `feat:` — new feature
- `fix:` — bug fix
- `docs:` — documentation changes
- `test:` — adding or updating tests
- `refactor:` — code restructuring without behavior change
- `chore:` — maintenance tasks (CI, dependencies, etc.)

For multi-component changes, include the component:
`feat(feed): add OPML import parser`

### Pull Request Checklist

- [ ] Tests pass (`cargo test --all-features`)
- [ ] Clippy passes (`cargo clippy --all-features --all-targets -- -D warnings`)
- [ ] Formatting passes (`cargo fmt --all --check`)
- [ ] Commits are signed off (DCO)
- [ ] PR description follows the template

## Architecture Guidelines

### kento-core Must Have Zero I/O

The core library (`crates/kento-core/`) must not depend on networking, file system
access, or platform-specific APIs. All I/O happens in platform-specific code
(CLI, iOS, web). This keeps the core testable and compilable to WASM.

### Unified Content Model

All content types — feed items, articles, bookmarks, highlights, PDFs, newsletters —
share a single `document` entity with a `content_type` discriminator. Content type
is a filter, not a silo. Changes to the domain model must consider all content
types — never introduce type-specific silos.

### Error Handling

- Use `thiserror` for library errors in core crates.
- Use `anyhow` only in binary crates (`kento-cli`).

## Developer Certificate of Origin (DCO)

All contributions to this project must be signed off under the
[Developer Certificate of Origin](DCO) (DCO). By signing off your commits, you
certify that you wrote the code or have the right to submit it under the
project's license.

Add the sign-off to your commits with `git commit -s` or manually:

```text
Signed-off-by: Your Name <your.email@example.com>
```

This is a lightweight alternative to a CLA (Contributor License Agreement),
used by projects like the Linux kernel and many CNCF projects.

## License

All of kento is licensed under [AGPL-3.0-only](LICENSE). The kento name, mark and icon are
covered by the [names policy](TRADEMARKS.md), not by the licence. Material from elsewhere is
listed, with its own terms, in [THIRD_PARTY.md](THIRD_PARTY.md).

A Rust dependency the app ships must pass `deny.toml`
(`cargo deny --manifest-path crates/kento-uniffi/Cargo.toml --locked check licenses sources`).
A Swift or binary dependency, or a new MPL-2.0 crate, needs its licence checked by hand.
