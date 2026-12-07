# kento — Brand Guidelines

kento is a kafkade app. It shares the kafkade app system with its siblings
[brega](https://github.com/kafkade/brega/blob/main/brand/brand-guidelines.md),
[toku](https://github.com/kafkade/toku/blob/main/brand/brand-guidelines.md),
[fond](https://github.com/kafkade/fond/blob/main/brand/brand-guidelines.md),
[ldgr](https://github.com/kafkade/ldgr/blob/main/brand/brand-guidelines.md), and
[rook](https://github.com/kafkade/rook/blob/main/brand/brand-guidelines.md): the Flexoki
palette, Space Grotesk and IBM Plex, a flat mark on the rounded tile, and the ember dot as
the family signature. Each app owns one colour; kento's is sumi, the family's one neutral
tile.

Open [preview.html](preview.html) in a browser to see every variation side by side. The
concept rounds that led here are archived in
[kafkade/brand](https://github.com/kafkade/brand/tree/main/explorations/kento).

## The mark

A closing quotation mark whose second ball is the ember dot. A highlight is a quotation you
keep, and kento brings it back.

- **Two balls** of the same size: outer radius 156, 56 units apart, centred on the grid.
  The first is solid; the second is a 36-unit ring.
- **Two tails** of the family's 96-unit stroke with round caps. Each hangs from the right
  of its ball and ends under the ball's left edge.
- **The dot** (radius 100) is the kafkade signature, set into the second ball's ring with a
  20-unit cut-out, as in toku and rook. The cut shows whatever is behind, so one geometry
  serves light, dark, and tinted.
- **The second tail grows from the ring's outside.** It is masked so it never enters the
  cut-out or covers the dot.
- The mark spans 172–852 on the 1024 grid.
- The name: *kentō* (見当) are the woodblock printer's registration marks that make every
  pass line up; the word also means one's bearings. The story is for the about screen and
  the website, not the icon.

## Name

- Always lowercase: **kento**, including the wordmark, the app's display name, and the start
  of a sentence. Formerly *pergamon*.
- The endorsement line is **by kafkade**, set in IBM Plex Mono.

## Colour

| Name | Hex | Role |
| --- | --- | --- |
| Sumi | `#282726` | Light tile. kento's own colour (Flexoki base-900, the shared ink). |
| Light grey | `#B7B5AC` | Glyph on the dark tile (Flexoki base-300). |
| Ember, dark | `#D14D41` | The dot on sumi and in dark. |
| Ember | `#AF3029` | The dot in lockups on paper backgrounds. |
| Night | `#1C1B1A` | Dark tile; wordmark on light backgrounds. |
| Paper | `#FFFCF0` | Glyph on sumi; light background; wordmark on dark. |

Paper on sumi is 14.5 : 1 and bright ember on sumi 3.4 : 1, so the dot needs no paper seat;
its ring belongs to the quotation mark. Light grey on night is 8.4 : 1. Sumi is the colour
of the printer's ink, and as a neutral tile it keeps ember the one colour in the mark. The
dark appearance keeps the night tile, which is close to sumi, so dark differs mainly by the
softer glyph. Figures come from `tools/contrast.py`; every app's tile colour and measured
contrast are in the
[colour registry](https://github.com/kafkade/brand/blob/main/docs/colour-registry.md).

## Typography

- **Wordmark:** Space Grotesk SemiBold, tracking −0.02em, outlined in the SVGs so it
  renders without the font installed.
- **Display:** Space Grotesk. **Body:** IBM Plex Sans. **Labels and code:** IBM Plex Mono.
- In the app, use the platform system fonts for interface text and keep the brand faces for
  marketing surfaces.

## Variations

| Use | File |
| --- | --- |
| App icon, light (default) | `assets/kento-icon-light.svg` |
| App icon, dark | `assets/kento-icon-dark.svg` |
| App icon, tinted | `assets/kento-icon-tinted.svg` |
| App icon, dimensional finish (marketing only) | `assets/kento-icon-dimensional.svg` |
| Single-colour glyph (menu bar, templates, favicons on busy backgrounds) | `assets/kento-glyph.svg` |
| Wordmark only | `assets/kento-wordmark.svg` |
| Horizontal lockup, light / dark backgrounds | `assets/kento-lockup-horizontal-paper.svg`, `assets/kento-lockup-horizontal-night.svg` |
| Horizontal lockup, on sumi | `assets/kento-lockup-horizontal-sumi.svg` |
| Stacked lockup, light / dark | `assets/kento-lockup-stacked-paper.svg`, `assets/kento-lockup-stacked-night.svg` |
| GitHub social preview | `social/banner-github-1280x640.png` (upload in repository settings) |

`kento-icon-*.svg` include the rounded tile and are for documents, websites, and
presentations. Use the full-bleed sources below for the real app icon.

## App icon

`assets/app-icon/` holds full-bleed squares with no rounded corners and no transparency; iOS
and macOS apply the mask:

- `kento-appicon-{light,dark,tinted}-1024.svg` and `.png`: one 1024×1024 image per iOS 26
  appearance.
- `layers/quotes.svg` and `layers/dot.svg`: separate foreground layers for Icon Composer
  (`.icon`), with sumi `#282726` as the background fill. The same layers serve every
  appearance. Let the system add the Liquid Glass highlights; don't bake shadows or
  gradients into the layers.

## Clear space and minimum size

- Keep at least one dot diameter clear around the icon and around any lockup.
- The icon holds down to 16 px. Below 24 px in a lockup, drop "by kafkade".

## Don't

- Let the second tail run into the ring, close the cut-out, take the dot out of its ring, or
  fill the second ball.
- Turn it into an opening quotation mark (66), mirror it, or add a third ball.
- Make the balls different sizes or close the 56-unit gap.
- Recolour the dot.
- Use brega's yellow, toku's teal, fond's olive, ldgr's navy, or rook's blue as kento's tile.
- Set the wordmark in another typeface, in capitals, or with a capital K.
- Stretch, rotate, outline, or add effects to any asset.

## Rollout

Still to do (#256): the app icon in the asset catalog, the lowercase display name with the
signing work (#248), the README lockup, the social preview upload, and the website in
[kafkade/app-sites](https://github.com/kafkade/app-sites). Rules shared by every kafkade app
live in [kafkade/brand](https://github.com/kafkade/brand).

## Regenerating

Every SVG, `preview.html`, and `fonts/` are generated by [build.py](build.py). It holds
kento's mark, colours, and copy; the tile, wordmark, lockups, app icons, banner, and preview
come from the shared
[`kafkade_brand`](https://github.com/kafkade/brand/tree/main/kafkade_brand) generator,
pinned by commit in `requirements.txt`. Edit `build.py` rather than the outputs, then run
from the repository root:

```sh
python3 -m venv /tmp/kento-brand
/tmp/kento-brand/bin/pip install -r brand/requirements.txt
/tmp/kento-brand/bin/python brand/build.py
```

Export the PNGs from the SVGs at their native size with `rsvg-convert` (librsvg):

```sh
cd brand
for m in light dark tinted; do
  rsvg-convert -w 1024 -h 1024 -b "#000000" \
    "assets/app-icon/kento-appicon-$m-1024.svg" -o "assets/app-icon/kento-appicon-$m-1024.png"
done
rsvg-convert -w 1280 -h 640 social/banner-github-1280x640.svg -o social/banner-github-1280x640.png
```

## Licensing

- The kento name, mark, and wordmark identify kafkade's app. The repository's Apache-2.0
  licence covers the code and does not grant trademark rights. Use the assets to refer to
  kento; don't use them for other products or in ways that suggest endorsement.
- The fonts in `fonts/` are distributed under the SIL Open Font License 1.1
  (`fonts/OFL-*.txt`).
