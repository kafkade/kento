<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/assets/kento-lockup-horizontal-night.svg">
    <img src="brand/assets/kento-lockup-horizontal-paper.svg" alt="kento" width="360">
  </picture>
</p>

# kento

**A private reading system for iPhone and Mac.**

Subscribe to feeds. Save articles. Keep the passages that matter. See them again before you
forget them. Own every byte.

kento replaces four services with one local-first app:
[Inoreader](https://www.inoreader.com/) (RSS),
[Readwise Reader](https://readwise.io/read) and Pocket (read-later),
[Raindrop.io](https://raindrop.io/) (bookmarks),
and [Readwise](https://readwise.io/) (highlights and spaced repetition).

> **Status:** re-baselined to an **iPhone + Mac alpha**
> ([ADR-034](docs/adr/034-iphone-mac-first-product-direction.md)). Scope, requirements, and the
> release gate are in [docs/release-alpha.md](docs/release-alpha.md). The Rust core, storage,
> feeds, extraction, importers, highlights, and FSRS review are built; the Apple app has the
> reader, triage, highlights, review, search, organization, and backup, and is gaining feed
> refresh, save-and-extract, importers, a Mac target, and CloudKit sync. The CLI is kept as a
> developer tool; the web UI, self-hosted relay, and Obsidian plugin are dormant.

---

## Why "kento"?

*Kentō* (見当) are the two small marks a Japanese woodblock printer carves into the block: an
L-shaped corner (*kagi kentō*) and a straight edge (*hikitsuke kentō*). The printer sets each
sheet against them, so every pass lands in exactly the same place and every colour lines up.
In everyday Japanese the word also means your bearings: *kentō o tsukeru*, to get a sense of
where you are.

That is the app's job. Feeds, saved pages, highlights, and reviews arrive in many passes;
kento makes them line up in one place, and keeps your bearings in what you have read.

The name is written in lowercase everywhere, like the other
[kafkade apps](https://github.com/kafkade/brand). The project was called *pergamon* until
December 2026; it was renamed because a reading app with that name already ships on the App
Store.

---

## Principles

- **Your data, your machine.** Everything lives in a local SQLite database. No accounts,
  no servers, no cloud required — a fresh install needs no sign-up and no key ceremony.
  Export everything at any time.
- **No social features.** No sharing, following, or collaborative collections. This is a
  personal tool for a personal library.
- **One library, not five apps.** Feeds, articles, bookmarks, highlights, and PDFs flow
  into a single searchable, taggable collection. Content type is a filter, not a silo.
- **Import everything.** Bring your Inoreader feeds, Raindrop bookmarks, Readwise
  highlights, Pocket saves, and Kindle clippings. Years of curation should transfer in
  minutes.
- **iPhone and Mac first.** A native SwiftUI app on both, built on a shared Rust core.
  The CLI/TUI stays as a developer tool.
- **Retain, don't just save.** Built-in spaced repetition resurfaces your highlights so
  knowledge sticks — not just accumulates.
- **Open source.** AGPL-3.0-only, so every changed copy that's shared stays open too.

## Features

### Implemented (Rust core and CLI)

- 📡 RSS/Atom/JSON Feed subscription with conditional GET, feed health tracking, and folder management
- 📑 Read-later with full article extraction, offline reading, and TUI reader with vim-style keybindings
- 🔖 Bookmark management with nested collections, tags, bulk operations, and full-text search
- 🔍 Full-text search across all content types (SQLite FTS5) with faceted filters
- ✏️ Highlights and notes: create, list, search, export, and TUI capture
- 🧠 Spaced repetition with FSRS-5 algorithm: review queue, interactive TUI sessions, retention stats
- 📚 Kindle My Clippings.txt import with highlight and note extraction
- 📥 Readwise CSV import with tags, source grouping, and provenance tracking
- 📥 Import from OPML, Raindrop.io (CSV), and Pocket (HTML) with dry-run and idempotent re-import
- 📤 Export: OPML feeds, full backup (plaintext ZIP-of-JSON, excludes key material; optional passphrase-encrypted archive), highlight export (Markdown/JSON)
- 🔑 Key package export/import (`device-key export-package`): passphrase-wraps the account root key so a full recovery is possible from a client alone
- 🔄 Optional end-to-end-encrypted multi-device sync (opt-in, off by default): explicit **create / join / attach** account flows so a second device never silently duplicates your account, with a **recovery code surfaced at account creation** (`sync-device bootstrap`) that only you can keep — the server cannot recover it for you
- Authenticated relay attach preserves the canonical local content ID and existing keys through explicit empty-namespace binding; occupied legacy namespaces are refused, never silently re-IDed. This auth plane is **not yet externally security-reviewed; do not deploy it to production**.
- 📝 Stable export contracts: general-purpose Markdown (frontmatter, backlinks, slug templates) and versioned JSON
- 🔌 Obsidian plugin for syncing highlights and notes to your vault
- 🔗 URL canonicalization, duplicate detection, and link health checking
- 🏗️ TUI with vim-style keybindings for reading, triage, highlighting, and reviewing
- ⚙️ Configuration file (TOML), shell completions (bash/zsh/fish/PowerShell)

### In the alpha (iPhone + Mac)

See [docs/release-alpha.md](docs/release-alpha.md) for the requirements and their status:
feed subscribe and refresh on device, save-and-extract from the share sheet, importers in the
app, a native Mac target, and opt-in end-to-end-encrypted sync through your own iCloud.

### Dormant

The web interface, the self-hosted sync relay and managed hosting, the Obsidian plugin, and
the Phase 8 ideas (newsletters, browser extension, AI) stay in the repository but are paused
until the alpha is in daily use.

## Architecture

Cargo workspace following the [kafkade project DNA](https://github.com/kafkade):

```text
kento/
├── crates/
│   ├── kento-core/          # Domain models, state machine, FSRS-5 engine (zero I/O)
│   ├── kento-storage/       # SQLite + FTS5, migrations, content archival
│   ├── kento-feed/          # RSS/Atom/JSON Feed parsing, OPML, discovery
│   ├── kento-extract/       # Article extraction, PDF parsing, HTML sanitization
│   ├── kento-import/        # Importers (Inoreader, Raindrop, Readwise, Pocket, Kindle)
│   ├── kento-export/        # Exporters (OPML, JSON, CSV, Markdown, Obsidian)
│   ├── kento-cli/           # CLI + TUI developer tool (clap + ratatui)
│   ├── kento-server/        # Axum web server + admin diagnostics (dormant)
│   ├── kento-sync-server/    # E2E-encrypted multi-device sync server (dormant)
│   ├── kento-crypto/        # Client end-to-end encryption (zero I/O)
│   ├── kento-keystore/      # Encrypted key store
│   ├── kento-sync/          # Client sync engine
│   └── kento-uniffi/        # UniFFI facade for the Apple app
├── apps/
│   ├── ios/                 # SwiftUI app, KentoKit, share extension
│   └── obsidian-plugin/     # Obsidian community plugin (TypeScript, dormant)
└── docs/
    ├── roadmap.md           # Full product roadmap
    └── adr/                 # Architecture Decision Records
```

## Tech Stack

| Component | Choice |
|-----------|--------|
| **Language** | Rust (core), Swift (app) |
| **Apple app** | SwiftUI, UniFFI, XcodeGen |
| **Database** | SQLite with FTS5 |
| **CLI** | clap v4 |
| **TUI** | ratatui + crossterm |
| **Feed parsing** | feed-rs |
| **Article extraction** | readability + ammonia |
| **Spaced repetition** | FSRS-5 (pure Rust implementation) |
| **HTTP** | reqwest (rustls) |

## Developer CLI

The `kento` CLI and TUI cover every core feature and are kept building as a developer
tool. They are not released during the alpha. Point them only at a scratch library, never at
the app's live library.

```sh
kento feed add https://example.com/feed.xml     # Subscribe to a feed
kento feed refresh                               # Fetch new articles
kento read                                       # Open the TUI reader
kento save https://example.com/article           # Save for later
kento search "distributed systems"               # Full-text search everything
kento highlight add <id> --quote "key idea"      # Capture a highlight
kento review start                               # Spaced repetition session
kento import opml ~/subscriptions.opml           # Bring your feeds
kento import kindle ~/My\ Clippings.txt          # Bring your Kindle highlights
kento export backup -o library.zip               # Full backup
```

## Self-hosting with Docker (dormant)

The web server and sync relay are dormant during the alpha; their image workflows are in
`.github/dormant-workflows/`. You can still build and run them locally.

Run the web server in a container with persistent storage:

```sh
docker compose up -d
# server on http://localhost:3000
```

See **[docs/docker.md](docs/docker.md)** for configuration, data persistence,
reverse-proxy (TLS) setup, and backups.

To self-host the optional end-to-end-encrypted **sync server**, see
**[docs/sync-server.md](docs/sync-server.md)**:

```sh
docker compose -f docker-compose.sync-server.yml up -d
# blind relay on http://localhost:8787 (put it behind a reverse proxy)
```

## Documentation

- **[Alpha scope and release gate](docs/release-alpha.md)** — what the iPhone + Mac alpha includes
- **[Product Roadmap](docs/roadmap.md)** — long-term vision and history
- **[Architecture Decision Records](docs/adr/)** — ADRs covering core design choices
- **[Apple app](apps/ios/README.md)** — building and running the SwiftUI app
- **[Docker / self-hosting guide](docs/docker.md)** — run the web server with Docker
- **[Sync server self-hosting guide](docs/sync-server.md)** — run the E2EE sync server with Docker

## Related Projects

kento is part of the [kafkade](https://github.com/kafkade) family of private, local-first
apps:

| Project | Purpose |
|---------|---------|
| [brega](https://github.com/kafkade/brega) | Tasks, habits, and capacity |
| [toku](https://github.com/kafkade/toku) | A private personal library |
| [fond](https://github.com/kafkade/fond) | Recipes and cooking |
| [ldgr](https://github.com/kafkade/ldgr) | Zero-knowledge personal finance |
| [rook](https://github.com/kafkade/rook) | A training journal |

## License

[AGPL-3.0-only](LICENSE). The kento name, mark and icon are covered by the
[names policy](TRADEMARKS.md), not by the licence. Material from elsewhere keeps its own terms
([THIRD_PARTY.md](THIRD_PARTY.md)). Releases and source published before 2026-12-29 stay
available under their earlier terms: Apache-2.0, with the server crates under AGPL-3.0. Why:
[kafkade's licensing decision](https://github.com/kafkade/kafkade-core/blob/main/docs/licensing.md).
