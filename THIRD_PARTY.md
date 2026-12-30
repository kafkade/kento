# Third-party content

kento is licensed under AGPL-3.0-only (see [`LICENSE`](LICENSE)); its name, mark
and icon are covered by the [names policy](TRADEMARKS.md). This file lists what
in this repository came from elsewhere. Each item keeps its own terms. Rust
dependencies are fetched by Cargo, listed in `Cargo.lock`, and the ones the app
ships are checked by [`deny.toml`](deny.toml). The dormant Obsidian plugin's npm
dependencies are listed in `apps/obsidian-plugin/package-lock.json` and aren't
in this repository.

## Fonts

- **IBM Plex** and **Space Grotesk**, subset by `brand/build.py` for the
  wordmark, lockups and `brand/preview.html`. They aren't in the app.
- **License**: SIL Open Font License 1.1, with the licence files alongside
  (`brand/fonts/OFL-IBMPlex.txt`, `brand/fonts/OFL-SpaceGrotesk.txt`).
- **Files**: `brand/fonts/`

## htmx and Pico CSS (dormant web UI)

- **Source**: [htmx](https://htmx.org) 2.0.4 and [Pico CSS](https://picocss.com)
  2.0.6, served by the dormant `kento-server` web UI. They aren't in the app.
- **License**: htmx is Zero-Clause BSD; Pico CSS is MIT, with its notice kept
  at the top of the file.
- **Files**: `crates/kento-server/static/htmx.min.js`,
  `crates/kento-server/static/pico.min.css`

## Spec Kit

- **Source**: [github/spec-kit](https://github.com/github/spec-kit) 1.5.0 and
  its Git extension 1.0.11, development tools for writing specifications.
- **Files**: the scripts, templates, workflows and skills listed in
  `.specify/integrations/speckit.manifest.json` and
  `.specify/integrations/claude.manifest.json`, and the extension in
  `.specify/extensions/git/` with the skills it generates in
  `.claude/skills/speckit-git-*`. They aren't part of the app.
- **License**: MIT, with this notice:

```text
MIT License

Copyright GitHub, Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## kafkade's Spec Kit preset

- **Source**: [kafkade/agentkit](https://github.com/kafkade/agentkit), by
  kafkade, installed in `.specify/presets/kafkade/` and generated from there
  into `.specify/` and `.claude/skills/`. A development tool, not part of the
  app.
- **License**: MIT, as `.specify/presets/kafkade/preset.yml` declares.

## kento's own content

Test data (feeds, web pages, import files, crypto vectors) is made up for
kento, with example domains; the page fixtures quote two well-known short
sayings, credited. All of it is under kento's licence.
