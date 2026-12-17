---
name: md-lint
description: >
  Lint markdown documents using markdownlint rules. This skill should run
  automatically every time you create or edit a markdown file. Invoke explicitly
  when the user asks to "lint markdown", "check markdown", "fix markdown",
  or "validate docs".
---

# Markdown Lint

Lint markdown files after every create or edit, using the project's
`.markdownlint-cli2.jsonc` (the same file CI's *Markdown lint* job uses).

## When to Run

Run this skill automatically:

- After creating any `.md` file
- After editing any `.md` file
- When the user explicitly asks to lint or validate markdown

## Steps

### 1. Run the linter

Run the version CI's action bundles, from the repository root:

```sh
npx markdownlint-cli2@0.24.2 "**/*.md"
```

`.markdownlint-cli2.jsonc` is the only source of truth for enabled rules and
ignored paths; read it rather than relying on a copy here. Today it enables
every rule except MD013 (line length), MD036 (emphasis as heading), MD041
(first-line heading) and MD060 (table column style), and allows only `a`,
`img`, `p`, `picture` and `source` as inline HTML (MD033). It skips
git-ignored files and the generated `.specify/` and `.claude/`.

If `npx` isn't available, check the document by hand against the rules below.

### 2. Check the document against enabled rules

For every markdown file you just created or edited, verify compliance with these rules (grouped by category):

#### Headings

- **MD001** — Heading levels increment by one (no skipping from `#` to `###`)
- **MD003** — Consistent heading style (use ATX `#` style throughout)
- **MD018** — Space after `#` in headings (`# Heading`, not `#Heading`)
- **MD019** — Single space after `#` (not `#  Heading`)
- **MD022** — Blank line before and after headings
- **MD024** — No duplicate heading text within the same nesting level
- **MD025** — Single top-level heading (`# Title`) per document

#### Lists

- **MD004** — Consistent unordered list style (use `-` throughout)
- **MD005** — Consistent indentation for list items at the same level
- **MD007** — Unordered list indentation (2 spaces)
- **MD030** — Spaces after list markers (single space after `-`, `*`, or `1.`)
- **MD032** — Blank line before and after lists

#### Whitespace

- **MD009** — No trailing spaces at end of lines
- **MD010** — No hard tabs (use spaces)
- **MD012** — No multiple consecutive blank lines
- **MD027** — No multiple spaces after blockquote marker `>`
- **MD047** — Files should end with a single newline character

#### Links and Images

- **MD011** — No reversed link syntax (`[text](url)` not `(text)[url]`)
- **MD034** — No bare URLs (use `<url>` or `[text](url)`)
- **MD042** — No empty links (`[text]()` is invalid)
- **MD045** — Images should have alt text (`![alt](image.png)`)
- **MD053** — Link and image reference definitions must be used (no orphaned references)

#### Code

- **MD014** — Don't prefix all shell commands with `$` unless showing output
- **MD031** — Blank line before and after fenced code blocks
- **MD038** — No spaces inside code spans (`` `code` `` not `` ` code ` ``)
- **MD040** — Fenced code blocks should specify a language (` ```json ` not ` ``` `)
- **MD046** — Consistent code block style (use fenced ` ``` `, not indented)
- **MD048** — Consistent fenced code block style (use backticks `` ` ``, not tildes `~`)

#### Structure

- **MD028** — No blank line inside a blockquote (looks like separate blockquotes)
- **MD033** — Inline HTML only from the allowed list above

#### Tables

- **MD055** — Consistent table pipe style (leading and trailing pipes)
- **MD056** — Table column count should be consistent across rows

### 3. Fix violations

When you find violations:

1. Fix them directly in the same edit pass — do not just report them
2. If a fix would change the meaning or intent of the content, note it to the user instead of auto-fixing
3. Common auto-fixes:
   - Add missing blank lines around headings, lists, and code blocks
   - Remove trailing whitespace
   - Remove consecutive blank lines (keep one)
   - Add language identifiers to fenced code blocks
   - Fix heading level increments
   - Ensure file ends with a single newline

### 4. Do NOT flag these (disabled rules)

- Long lines (MD013 is off): do not wrap or warn about long lines
- Bold or italic lines used as labels (MD036 is off)
- First line not being a heading (MD041 is off)
- Unaligned table pipes (MD060 is off)

GitHub alerts (`> [!NOTE]`) are Markdown, not HTML, and are always fine.
