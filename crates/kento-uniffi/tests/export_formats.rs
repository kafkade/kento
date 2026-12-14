//! OPML and JSON export through the app (spec US4, FR-015): the files follow
//! the published formats and are written atomically.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{TempDir, path_string, seed_file};
use kento_uniffi::Library;

fn library(dir: &TempDir) -> std::sync::Arc<Library> {
    seed_file(&dir.db(), "E");
    Library::open(path_string(&dir.db())).unwrap()
}

#[test]
fn opml_keeps_every_feed_and_folder() {
    let dir = TempDir::new("export-opml");
    let lib = library(&dir);
    let out = dir.file("subscriptions.opml");
    let count = lib.export_opml(path_string(&out)).unwrap();
    assert_eq!(count, 1);
    assert!(!dir.file("subscriptions.opml.partial").exists());

    let doc = kento_feed::parse_opml(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(doc.outlines.len(), 1, "one folder at the root");
    let folder = &doc.outlines[0];
    assert_eq!(folder.text, "E folder");
    assert_eq!(folder.children.len(), 1);
    assert_eq!(
        folder.children[0].xml_url.as_deref(),
        Some("https://example.com/E/feed.xml")
    );
}

#[test]
fn json_follows_the_export_schema() {
    let dir = TempDir::new("export-json");
    let lib = library(&dir);
    let out = dir.file("library.json");
    let count = lib.export_json(path_string(&out)).unwrap();
    assert!(count >= 2, "post and bookmark");
    assert!(!dir.file("library.json.partial").exists());

    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert!(json["kento_version"].is_string());
    assert!(json["exported_at"].is_string());
    assert_eq!(json["item_count"].as_u64(), Some(count));
    let items = json["items"].as_array().unwrap();
    assert_eq!(items.len() as u64, count);
    let post = items.iter().find(|i| i["title"] == "E post").unwrap();
    for field in [
        "id",
        "title",
        "content_type",
        "status",
        "created_at",
        "updated_at",
    ] {
        assert!(!post[field].is_null(), "missing {field}");
    }
    assert_eq!(
        post["content_text"],
        "The quick brown fox jumps over the lazy dog."
    );
    assert_eq!(post["tags"][0], "E-tag");
    assert_eq!(post["highlights"].as_array().unwrap().len(), 1);
    assert_eq!(post["notes"].as_array().unwrap().len(), 1);
}

#[test]
fn failed_export_leaves_no_file() {
    let dir = TempDir::new("export-fail");
    let lib = library(&dir);
    let out = dir.file("missing-dir").join("library.json");
    assert!(lib.export_json(path_string(&out)).is_err());
    assert!(!out.exists());
}
