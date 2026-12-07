# kento — Obsidian Plugin

Browse, search, and insert references to your [kento](https://github.com/kafkade/pergamon) highlights and bookmarks directly inside Obsidian.

## How It Works

1. **Export from kento** — Run `kento export obsidian --vault /path/to/vault` to export highlights and bookmarks as Markdown notes with frontmatter.
2. **Browse in Obsidian** — Use the command palette (`Ctrl/Cmd+P`) → *Browse kento items* to fuzzy-search your library.
3. **Insert references** — Use *Insert kento reference* to drop a wikilink, markdown link, or embed at your cursor.

The plugin is a **read-only consumer** — it never modifies the exported files. kento owns the export folder; you own everything else in your vault.

## Data Flow

```text
kento CLI → export → vault/{folder}/
                              ├── Highlights/
                              │   └── {source}--{uuid}.md
                              ├── Bookmarks/
                              │   └── {bookmark}--{uuid}.md
                              └── .kento/
                                  └── manifest.json  ← plugin reads this
```

The plugin reads `manifest.json` via Obsidian's Vault API (no Node `fs`, no network calls) to build its search index.

## Commands

| Command | Description |
|---------|-------------|
| **Browse kento items** | Fuzzy-search all exported items and open them |
| **Insert kento reference** | Search and insert a wikilink/link/embed at cursor |
| **Reload kento manifest** | Re-read the manifest after a fresh export |
| **Show kento stats** | Display item counts and last export time |

## Settings

| Setting | Default | Description |
|---------|---------|-------------|
| kento folder | `kento` | Folder where kento exports notes. Must match `--folder` flag. |
| Insert format | Wikilink | How references are inserted: wikilink, markdown link, or embed |
| Show ribbon icon | On | Toggle the kento icon in the left ribbon |

## Installation

### From Obsidian Community Plugins (coming soon)

1. Open Settings → Community Plugins → Browse
2. Search for "kento"
3. Install and enable

### Manual Installation

1. Build the plugin: `npm install && npm run build`
2. Copy `main.js`, `manifest.json`, and `styles.css` to `{vault}/.obsidian/plugins/kento/`
3. Enable "kento" in Settings → Community Plugins

## Development

```sh
cd apps/obsidian-plugin
npm install
npm run dev    # watch mode with hot reload
npm run build  # production build
npm run lint   # type-check
```

## Requirements

- Obsidian ≥ 1.0.0
- kento CLI (`kento export obsidian`)

## License

Apache-2.0 — same as the main kento project.
