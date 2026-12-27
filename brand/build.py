"""Generate the kento brand assets and the preview page.

Run from the repository root (see brand/brand-guidelines.md, "Regenerating"):

    python3 -m venv /tmp/kento-brand
    /tmp/kento-brand/bin/pip install -r brand/requirements.txt
    /tmp/kento-brand/bin/python brand/build.py

The shared tile, wordmark, lockups, app icons, banner, and preview come from the
kafkade_brand package (kafkade/brand); this file holds only kento's mark, colours, and copy.
Writes SVGs to brand/assets/ and brand/social/, brand/preview.html, and brand/fonts/.
"""
import itertools
import pathlib

from kafkade_brand import App, C, TILE, build, circle_path

C = {**C, "sumi": "#282726", "sumiLight": "#B7B5AC",
     "tint": "#94928B"}   # paper at TINT over sumi, drawn opaque for the Icon Composer layer

# Closing quotation mark (99) on the 1024 grid (see brand-guidelines.md, "The mark"): one
# comma laid over another, like two passes of the same block.
R = 190                       # both balls' radius
XL, XR, Y = 366, 646, 390     # ball centres: the commas overlap by 100
DOT, INSET = 104, 20          # ember dot; the cut-out round it
TINT = 0.5                    # the comma behind: the glyph colour at half opacity
BOTTOM = Y + 2.3 * R          # the tails' points


def comma(cx):
    """A ball whose right side sweeps down into a pointed tail."""
    return (f"M{cx - R},{Y} A{R},{R} 0 0 1 {cx + R},{Y} "
            f"C{cx + R},{Y + 1.2 * R:.0f} {cx + 0.25 * R:.0f},{Y + 2 * R:.0f} {cx - 0.7 * R:.0f},{BOTTOM:.0f} "
            f"C{cx - 0.2 * R:.0f},{Y + 1.85 * R:.0f} {cx + 0.02 * R:.0f},{Y + 1.45 * R:.0f} {cx},{Y + R} "
            f"A{R},{R} 0 0 1 {cx - R},{Y} Z")


BACK, FRONT = comma(XL), comma(XR)
CUT = f'<path d="{circle_path(XR, Y, DOT + INSET)}" fill="#000"/>'
DOT_PATH = circle_path(XR, Y, DOT)

_ids = itertools.count(1)


def masked(body, paint):
    """The canvas painted once with `paint` (a fill attribute or style) through a mask, so
    overlaps never darken. Ids are unique because the generator inlines the glyph many times."""
    mid = f"kento-ink-{next(_ids)}"
    return (f'<mask id="{mid}" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024">'
            f'{body}{CUT}</mask><rect width="1024" height="1024" {paint} mask="url(#{mid})"/>')


def quotes(paint):
    """Both commas in one ink: the back one at TINT, the front one solid over it, and the
    clearance round the dot cut through both."""
    return masked(f'<path d="{BACK}" fill="#fff" fill-opacity="{TINT}"/><path d="{FRONT}" fill="#fff"/>', paint)


def glyph(ink, dot, ink_opacity=1.0, shadow=False):
    """One geometry for every appearance: the cut-out shows whatever is behind."""
    f = ' filter="url(#lift)"' if shadow else ""
    paint = f'fill="{ink}"'
    return (f'<g{f}><g opacity="{ink_opacity}">{quotes(paint)}</g>'
            f'<path d="{DOT_PATH}" fill="{dot}"/></g>')


CONSTRUCTION = f'''<svg viewBox="0 0 1024 1024" role="img" aria-label="Construction grid of the kento glyph">
        <path d="{TILE}" fill="{C["paper2"]}" stroke="{C["hair"]}" stroke-width="3"/>
        <g stroke="{C["ember"]}" stroke-width="2" stroke-dasharray="8 8" opacity=".7" fill="none">
          <line x1="0" y1="512" x2="1024" y2="512"/><line x1="512" y1="0" x2="512" y2="1024"/>
          <line x1="0" y1="{Y}" x2="1024" y2="{Y}"/>
          <circle cx="{XL}" cy="{Y}" r="{R}"/><circle cx="{XR}" cy="{Y}" r="{R}"/>
          <line x1="{XL - R}" y1="{Y - R - 30}" x2="{XR + R}" y2="{Y - R - 30}"/>
        </g>
        {glyph(C["sumi"], C["emberDark"])}
        <g font-family="IBM Plex Mono" font-size="26" fill="{C["muted"]}">
          <text x="{XL - R}" y="{Y - R - 46}">balls r {R} · overlap {2 * R - (XR - XL)} · tint {TINT:.0%}</text>
          <text x="{XR + R}" y="{BOTTOM + 60:.0f}" text-anchor="end">inset {INSET} · dot r {DOT}</text>
        </g>
      </svg>'''

RULES = "\n        ".join([
    "<li><b>Two commas, one mark</b><span>A closing quotation mark, the same comma twice: ball radius 190, a pointed tail, the second laid 100 units over the first. A highlight is a quotation you keep.</span></li>",
    "<li><b>The tint</b><span>Solid is now; the tint is what came before: the passage as you first read it, behind the one that comes back. It is the glyph colour at 50 %, so every appearance stays one ink, and the front comma masks it, so the overlap never darkens.</span></li>",
    "<li><b>The dot</b><span>The kafkade dot, radius 104, set into the front comma with a 20-unit cut-out. The cut goes through both commas and shows whatever is behind, so one geometry serves light, dark, and tinted.</span></li>",
])

build(App(
    name="kento",
    root=pathlib.Path(__file__).parent,
    glyph=glyph,
    tile=C["sumi"],
    tile_light=C["sumiLight"],
    tile_name="sumi",
    light=(C["paper"], C["emberDark"]),
    dimensional=("#3A3836", "#1C1B1A", "#050505"),
    lockups=[
        ("horizontal-paper", "light", C["ink"], C["muted"], False),
        ("horizontal-night", "light", C["paper"], "#878580", False),
        ("stacked-paper", "light", C["ink"], C["muted"], True),
        ("stacked-night", "light", C["paper"], "#878580", True),
        ("horizontal-sumi", "dark", C["paper"], "#878580", False),
    ],
    layers={
        "comma-back.svg": masked(f'<path d="{BACK}" fill="#fff"/>', f'fill="{C["tint"]}"'),
        "comma-front.svg": masked(f'<path d="{FRONT}" fill="#fff"/>', f'fill="{C["paper"]}"'),
        "dot.svg": f'<path d="{DOT_PATH}" fill="{C["emberDark"]}"/>',
    },
    tinted_body=(
        f'<g opacity=".82">{quotes('style="fill:var(--tfg,#D6D4CC)"')}</g>'
        f'<path d="{DOT_PATH}" style="fill:var(--tfg,#D6D4CC);filter:brightness(1.12)"/>'),
    swatches=[
        ("Sumi", C["sumi"], "Light tile. kento's own colour", "paper"),
        ("Light grey", C["sumiLight"], "Glyph on dark", "ink"),
        ("Ember, dark", C["emberDark"], "The kafkade dot on sumi", "paper"),
        ("Ember", C["ember"], "The kafkade dot · lockups on paper", "paper"),
        ("Night", C["night2"], "Dark tile", "paper"),
        ("Paper", C["paper"], "Glyph · ground · wordmark on dark", "ink"),
    ],
    tints=[("Graphite", "#D6D4CC", "#2B2A29"), ("Ember", "#E8857B", "#2E1513"),
           ("Blue", "#9BC1E8", "#111C2C"), ("Ochre", "#E8C25A", "#2A2108"), ("Olive", "#B5C46E", "#1E2602")],
    tagline="Read it. Keep what matters. See it again.",
    ascender="k",
    descender="kento",
    hero="Feeds, saved pages, and highlights in one private library, on iPhone and Mac. The mark is a closing quotation mark, one comma laid over another, with the ember dot in the front one: the passage as you read it, then as kento brings it back.",
    hero_alt="kento app icon: a closing quotation mark, a solid paper comma holding a bright ember dot laid over a tinted one, on a sumi-ink tile",
    hero_shadow="rgba(5,5,5,.35)",
    clear_gradient=("#6F6E69", "#AF3029", "#282726"),
    appear_lead="One mark, four renderings. Light is the default: sumi ink, the colour of the printer's ink, with a paper glyph and the bright ember dot. Dark keeps the night tile and softens the glyph to light grey; the geometry never changes. Tinted is drawn by the system from luminance; the cut-out keeps the dot apart, and the dot stays the brightest element. Clear sits on the wallpaper as glass.",
    light_caption="sumi tile · paper glyph",
    dark_caption="night tile · light-grey glyph",
    sizes_lead="One solid comma, its tint behind, and a dot in a 20-unit cut-out. At 16 px the tint softens into the tile and the solid comma and dot carry the mark. Sizes in points, from App Store down to the menu bar.",
    construction=CONSTRUCTION,
    rules=RULES,
    palette_lead="Taken from kafkade's Flexoki colours. kento is the family's one neutral tile: sumi ink (Flexoki base-900, #282726), the colour of the woodblock printer's ink. Paper on sumi reads at 14.5 : 1 and bright ember at 3.4 : 1, so the dot needs no paper; the cut-out belongs to the quotation mark. The tint reads at 4.8 : 1 on sumi and 3.1 : 1 on night. brega owns yellow, toku teal, fond olive, ldgr navy, rook blue, and kafkade ember.",
))
