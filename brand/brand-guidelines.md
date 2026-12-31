# kento brand

These are kento's name, mark, and icons. The files are generated: kafkade draws them in its
private brand repository and copies them in here, so don't edit them in this repository. CI
checks every file against [`SHA256SUMS`](SHA256SUMS) and fails if one has changed.

## The files

| Path | What it is |
| --- | --- |
| `assets/kento-icon-{light,dark,tinted}.svg` | The app icon on its rounded tile, for documents, websites, and presentations |
| `assets/kento-glyph.svg` | The mark alone, in one colour (menu bar, templates, small favicons) |
| `assets/kento-wordmark.svg` | The name alone |
| `assets/kento-lockup-horizontal-{paper,night,sumi}.svg` | Icon and name side by side, for light, dark, and sumi backgrounds |
| `assets/kento-lockup-stacked-{paper,night}.svg` | Icon above name, for light and dark backgrounds |
| `assets/app-icon/kento.icon` | The app icon as an Icon Composer document, for light, dark, tinted, and clear; the app uses it, and the system adds the shadows |
| `assets/app-icon/kento-appicon-{light,dark,tinted}-1024.{svg,png}` | The 1024 px full-bleed app icon, one per appearance, with the shadows drawn in: for the web and older asset catalogs, never for Icon Composer |
| `assets/app-icon/layers/` | The layers alone, back to front: `comma-back` (the darker comma behind), `comma-front`, `well` (where the dot sits), and `dot` |
| `social/banner-github-1280x640.{svg,png}` | The repository's social preview |
| `SHA256SUMS` | The list of files above, with their hashes |

## Using the logo

The name is always lowercase: **kento**, including at the start of a sentence.

Do:

- use the files as they are, choosing the variant made for your background;
- keep clear space of at least one dot diameter around the icon and any lockup.

Don't:

- recolour the mark or the dot, or redraw, rearrange, or mirror its parts;
- stretch, rotate, outline, or add shadows, gradients, or other effects;
- set the wordmark in another typeface, in capitals, or with a capital K;
- use the name or logo in a way that suggests kafkade made, endorses, or supports your
  project or product.

How the names and logos may be used is set out in the [names policy](../TRADEMARKS.md). They
aren't covered by the repository's code licence.
