# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

Native SwiftUI app for iPhone and Mac (`apps/ios`, becoming one multiplatform target) is the
primary interface, on one Rust core through UniFFI. The CLI/TUI is an unreleased developer
tool; the web UI, self-hosted relay, and Obsidian plugin are dormant (ADR-034).

## Users

Heavy readers of the web: people who follow many feeds, save more articles than they read,
highlight what matters, and want to remember it. The first user is the owner, who reads on an
iPhone and a Mac and is moving years of history out of Inoreader, Pocket, Raindrop, Readwise,
and Kindle. Reading is private; there is no audience.

## Product Purpose

kento is a private, local-first reading system that replaces four tools: an RSS reader, a
read-later service, a bookmark manager, and highlight retention with spaced repetition. Feeds
and saved pages arrive in one inbox, get triaged, get read in a clean offline reader, and leave
behind highlights that come back for review. Success: the reader keeps up with what they
follow, finds what they saved, and remembers what they highlighted, all on their own devices.

## Positioning

One library instead of four subscriptions: every feed item, saved page, bookmark, and
highlight is the same kind of document, so triage, search, and review work across all of them.
Local-first with no kento account or servers; sync is opt-in and end-to-end encrypted through
the user's own iCloud. Spaced repetition is built in, not an export to another app.

## Operating Context

Triaging the inbox and reading on the iPhone in short sessions; saving pages from Safari's
share sheet; longer reading, organizing, importing, and review on the Mac; offline reading on
the go. Imports come from OPML, Readwise CSV, Kindle *My Clippings.txt*, Raindrop CSV, and
Pocket HTML.

## Capabilities and Constraints

See `README.md`, `docs/release-alpha.md` (current scope and requirement IDs), and
`docs/roadmap.md` (long-term vision). iPhone + Mac first; AGPL-3.0-only, with a names policy (`TRADEMARKS.md`).
The code and the repository use the new name too (`kento-*` crates, `kento` CLI, `KentoKit`,
`kafkade/kento`); only the Apple bundle identifiers still say pergamon.

## Brand Commitments

- The name is lowercase everywhere: **kento**, including the app display name and the start of
  a sentence.
- The name: *kentō* (見当), the woodblock printer's registration marks — an L-shaped corner
  (*kagi kentō*) and a straight edge (*hikitsuke kentō*) that make every pass line up; also
  one's bearings. Formerly *pergamon* (renamed for an App Store conflict, ADR-034).
- kento is a kafkade app and follows the kafkade app system
  ([kafkade/brand](https://github.com/kafkade/brand/blob/main/docs/app-system.md)): Flexoki
  palette, a flat mark of one or two shapes on the superellipse tile, the ember dot (`#AF3029`
  light / `#D14D41` dark) doing a job in the mark, one tile colour per app from the colour
  registry (not brega's yellow, toku's teal, fond's olive, ldgr's navy, or rook's blue), Space
  Grotesk SemiBold lowercase wordmark, IBM Plex for text, **by kafkade** endorsement.
- Mark (chosen 2026-12-06): a closing quotation mark whose second ball holds the ember dot in a
  ring with a cut-out, on a sumi-ink tile `#282726` (the family's one neutral tile); see
  `brand/brand-guidelines.md`. Built by `brand/build.py` through `kafkade_brand`.
- toku is also Japanese-named and also about reading; kento's mark and copy must stay clearly
  distinct from toku's pilcrow.
- Rejected across kafkade marks: category clichés (open books as the whole idea, RSS waves,
  bookmarks ribbons as the whole idea), cartoonish or puffy rendering, ornament, decorative
  cultural references, mountains and outdoor themes.

## Evidence on Hand

- No users, testimonials, ratings, or usage numbers exist; do not fabricate them.

## Product Principles

1. Your data, your devices: no kento account or servers, no analytics; the app's only network
   traffic is the feeds you subscribe to (and feed discovery on a site address you type), the
   pages you save, and, if you opt in, end-to-end encrypted sync through your own iCloud. Claims must match what ships
   (`docs/release-alpha.md` N-10).
2. One library, not four apps: content type is a filter, not a silo.
3. Keep what matters, and see it again: highlights become review cards.
4. Import everything; years of curation should move in minutes, idempotently.
5. iPhone + Mac first, on one shared Rust core (ADR-034).

## Accessibility & Inclusion

VoiceOver labels on all controls, Dynamic Type, and no meaning by colour alone
(`docs/release-alpha.md` N-07).
