//! # kento-feed
//!
//! RSS/Atom/JSON Feed parsing, OPML import/export, and feed discovery.
//!
//! This crate handles:
//! - Parsing RSS 2.0, Atom 1.0, and JSON Feed 1.1 formats (via `feed-rs`)
//! - OPML import and export for subscription lists
//! - Feed URL discovery from web page `<link>` tags

pub mod discover;
mod error;
mod html_text;
pub mod opml;
mod parser;

pub use discover::{FeedCandidate, discover};
pub use error::FeedError;
pub use html_text::html_to_text;
pub use opml::{OpmlDocument, OpmlOutline, count_outlines, generate_opml, parse_opml};
pub use parser::{ParsedEntry, ParsedFeed, parse_feed, parse_feed_as_published};
