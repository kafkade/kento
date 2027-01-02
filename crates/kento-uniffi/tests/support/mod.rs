//! Support for the feed tests: the fixture HTTP server and the feed fixtures.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc
)]

pub mod fixture_server;

/// The feed fixtures in `tests/fixtures/feeds/`.
pub mod fixtures {
    pub const RSS_30: &[u8] = include_bytes!("../fixtures/feeds/rss-30.xml");
    pub const ATOM: &[u8] = include_bytes!("../fixtures/feeds/atom.xml");
    pub const JSON_FEED: &[u8] = include_bytes!("../fixtures/feeds/feed.json");
    pub const UNDATED: &[u8] = include_bytes!("../fixtures/feeds/undated.xml");
    pub const NO_GUID: &[u8] = include_bytes!("../fixtures/feeds/no-guid.xml");
    pub const SITE_ONE: &[u8] = include_bytes!("../fixtures/feeds/site-one.html");
    pub const SITE_SEVERAL: &[u8] = include_bytes!("../fixtures/feeds/site-several.html");
    pub const SITE_NONE: &[u8] = include_bytes!("../fixtures/feeds/site-none.html");
    pub const BASE_HREF: &[u8] = include_bytes!("../fixtures/feeds/base-href.html");
    pub const NOT_A_FEED: &[u8] = include_bytes!("../fixtures/feeds/not-a-feed.txt");
}
