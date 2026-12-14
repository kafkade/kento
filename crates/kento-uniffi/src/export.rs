//! File exports for the app: atomic writes, OPML, and JSON (spec 001 FR-011,
//! FR-015). The assembly mirrors the CLI's `export opml` / `export json`.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use kento_core::model::{Feed, FeedFolder};
use kento_export::json::{
    JsonExportConfig, JsonExportItem, build_json_export, serialize_json_export,
};
use kento_feed::OpmlOutline;
use kento_storage::Database;
use uuid::Uuid;

use crate::KentoError;

fn storage_error(message: impl Into<String>) -> KentoError {
    KentoError::Storage {
        message: message.into(),
    }
}

/// Write `path` by running `write` against `path.partial`, syncing it, and
/// renaming it into place. On any error the partial file is removed and
/// nothing is left at `path`.
pub(crate) fn write_atomically<T, E>(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<T, E>,
) -> Result<T, KentoError>
where
    KentoError: From<E>,
{
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);

    let result = (|| {
        let file = File::create(&partial)
            .map_err(|e| storage_error(format!("cannot create {}: {e}", path.display())))?;
        let mut writer = BufWriter::new(file);
        let value = write(&mut writer)?;
        let file = writer
            .into_inner()
            .map_err(|e| storage_error(format!("cannot write {}: {e}", path.display())))?;
        file.sync_all()
            .map_err(|e| storage_error(format!("cannot write {}: {e}", path.display())))?;
        std::fs::rename(&partial, path)
            .map_err(|e| storage_error(format!("cannot write {}: {e}", path.display())))?;
        Ok(value)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

impl From<std::io::Error> for KentoError {
    fn from(err: std::io::Error) -> Self {
        storage_error(err.to_string())
    }
}

/// Export subscriptions as OPML; returns the feed count.
pub(crate) fn export_opml(db: &Database, path: &Path) -> Result<u64, KentoError> {
    let feeds = db.list_feeds()?;
    let folders = db.list_feed_folders()?;
    let outlines = opml_tree(&feeds, &folders);
    let xml = kento_feed::generate_opml("kento subscriptions", &outlines)
        .map_err(|e| storage_error(format!("cannot build OPML: {e}")))?;
    write_atomically(path, |w| w.write_all(xml.as_bytes()))?;
    Ok(u64::try_from(feeds.len()).unwrap_or(u64::MAX))
}

/// Export the library as JSON (with extracted text); returns the item count.
pub(crate) fn export_json(db: &Database, path: &Path) -> Result<u64, KentoError> {
    let items = db.list_content_items(None, None, None, None)?;
    let mut export_items = Vec::with_capacity(items.len());
    for item in &items {
        export_items.push(JsonExportItem {
            item: item.clone(),
            tags: db
                .tags_for_item(item.id)?
                .into_iter()
                .map(|t| t.name)
                .collect(),
            highlights: db.list_highlights(Some(item.id), None, None, None, None)?,
            notes: db.list_notes_for_item(item.id)?,
            bookmark_meta: db.get_bookmark_meta(item.id).ok(),
            feed_item_meta: db.get_feed_item_meta(item.id).ok(),
        });
    }
    let config = JsonExportConfig {
        pretty: true,
        include_content_text: true,
        kento_version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    let export = build_json_export(&config, &export_items);
    let json = serialize_json_export(&export, true)
        .map_err(|e| storage_error(format!("cannot build JSON export: {e}")))?;
    write_atomically(path, |w| w.write_all(json.as_bytes()))?;
    Ok(u64::try_from(export.item_count).unwrap_or(u64::MAX))
}

/// Folders (nested) with their feeds, then feeds outside any folder.
fn opml_tree(feeds: &[Feed], folders: &[FeedFolder]) -> Vec<OpmlOutline> {
    let mut by_folder: HashMap<Option<Uuid>, Vec<&Feed>> = HashMap::new();
    for feed in feeds {
        by_folder.entry(feed.folder_id).or_default().push(feed);
    }
    let mut outlines: Vec<OpmlOutline> = folders
        .iter()
        .filter(|f| f.parent_id.is_none())
        .map(|f| folder_outline(f, &by_folder, folders))
        .collect();
    if let Some(root) = by_folder.get(&None) {
        outlines.extend(root.iter().map(|f| feed_outline(f)));
    }
    outlines
}

fn folder_outline(
    folder: &FeedFolder,
    by_folder: &HashMap<Option<Uuid>, Vec<&Feed>>,
    all: &[FeedFolder],
) -> OpmlOutline {
    let mut children: Vec<OpmlOutline> = all
        .iter()
        .filter(|f| f.parent_id == Some(folder.id))
        .map(|f| folder_outline(f, by_folder, all))
        .collect();
    if let Some(feeds) = by_folder.get(&Some(folder.id)) {
        children.extend(feeds.iter().map(|f| feed_outline(f)));
    }
    OpmlOutline {
        text: folder.name.clone(),
        title: Some(folder.name.clone()),
        xml_url: None,
        html_url: None,
        feed_type: None,
        children,
    }
}

fn feed_outline(feed: &Feed) -> OpmlOutline {
    OpmlOutline {
        text: feed.title.clone(),
        title: Some(feed.title.clone()),
        xml_url: Some(feed.url.clone()),
        html_url: feed.site_url.clone(),
        feed_type: Some("rss".to_owned()),
        children: Vec::new(),
    }
}
