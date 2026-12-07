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

C = {**C, "sumi": "#282726", "sumiLight": "#B7B5AC"}

# Closing quotation mark (99) on the 1024 grid (see brand-guidelines.md, "The mark").
SW = 96                       # the tails: the family stroke
H = SW / 2
DOT, INSET, RING_W = 100, 20, 36   # ember dot; cut-out; ring, as in toku and rook
R = DOT + INSET + RING_W           # both balls' outer radius (156)
GAP = 56                           # between the balls, as rook's gaps
XL, XR = 512 - (GAP / 2 + R), 512 + (GAP / 2 + R)   # ball centres: the mark spans 172–852
Y = 421                            # ball centre line; the mark is centred on its box


def tail(cx):
    """The quotation mark's tail, hanging from the right of a ball and ending under its left edge."""
    x0 = cx + R - H
    return (f"M{x0:g} {Y} C{x0:g} {Y + 170} {cx - 10:g} {Y + 250} {cx - 110:g} {Y + 290}")


BALL = circle_path(XL, Y, R)
RING = circle_path(XR, Y, R) + " " + circle_path(XR, Y, R - RING_W)   # even-odd
DOT_PATH = circle_path(XR, Y, DOT)
TAIL_L, TAIL_R = tail(XL), tail(XR)

_ids = itertools.count(1)


def _mask():
    """The right tail never enters its ring: masked to the ring's outside, so the cut-out and
    the dot stay whole. Ids are unique because the generator inlines the glyph many times."""
    mid = f"kento-ring-{next(_ids)}"
    return mid, (f'<mask id="{mid}" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024">'
                 f'<rect width="1024" height="1024" fill="#fff"/>'
                 f'<path d="{circle_path(XR, Y, R - RING_W)}" fill="#000"/></mask>')


def quotes(paint):
    """The two balls and their tails, painted with `paint` (a fill/stroke colour or CSS)."""
    mid, mask = _mask()
    stroke = f'fill="none" stroke-width="{SW}" stroke-linecap="round"'
    return (f'{mask}<path d="{BALL}" {paint("fill")}/>'
            f'<path d="{RING}" fill-rule="evenodd" {paint("fill")}/>'
            f'<path d="{TAIL_L}" {stroke} {paint("stroke")}/>'
            f'<path d="{TAIL_R}" {stroke} {paint("stroke")} mask="url(#{mid})"/>')


def glyph(ink, dot, ink_opacity=1.0, shadow=False):
    """One geometry for every appearance: the cut-out shows whatever is behind."""
    f = ' filter="url(#lift)"' if shadow else ""
    return (f'<g{f}><g opacity="{ink_opacity}">{quotes(lambda a: f"{a}={chr(34)}{ink}{chr(34)}")}</g>'
            f'<path d="{DOT_PATH}" fill="{dot}"/></g>')


CONSTRUCTION = f'''<svg viewBox="0 0 1024 1024" role="img" aria-label="Construction grid of the kento glyph">
        <path d="{TILE}" fill="{C["paper2"]}" stroke="{C["hair"]}" stroke-width="3"/>
        <g stroke="{C["ember"]}" stroke-width="2" stroke-dasharray="8 8" opacity=".7" fill="none">
          <line x1="0" y1="512" x2="1024" y2="512"/><line x1="512" y1="0" x2="512" y2="1024"/>
          <line x1="0" y1="{Y}" x2="1024" y2="{Y}"/>
          <circle cx="{XR:.0f}" cy="{Y}" r="{DOT + INSET}"/>
          <line x1="{XL - R:.0f}" y1="{Y - R - 30}" x2="{XR + R:.0f}" y2="{Y - R - 30}"/>
        </g>
        {glyph(C["sumi"], C["emberDark"])}
        <g font-family="IBM Plex Mono" font-size="26" fill="{C["muted"]}">
          <text x="{XL - R:.0f}" y="{Y - R - 46}">balls r 156 · gap 56 · tails 96</text>
          <text x="{XR + R:.0f}" y="{Y + 380}" text-anchor="end">ring 36 · inset 20 · dot r 100</text>
        </g>
      </svg>'''

RULES = "\n        ".join([
    "<li><b>Two balls</b><span>A closing quotation mark, the same size twice: outer radius 156, 56 units apart, each with a 96-unit tail that ends under its ball's left edge. A highlight is a quotation you keep.</span></li>",
    "<li><b>The dot</b><span>The second ball is the kafkade dot, set into a 36-unit ring with a 20-unit cut-out, as in toku and rook. The cut shows whatever is behind, so one geometry serves light, dark, and tinted.</span></li>",
    "<li><b>The tail</b><span>The second tail grows from the ring's outside: it never enters the cut-out or covers the dot.</span></li>",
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
        "quotes.svg": quotes(lambda a: f'{a}="{C["paper"]}"'),
        "dot.svg": f'<path d="{DOT_PATH}" fill="{C["emberDark"]}"/>',
    },
    tinted_body=(
        f'<g opacity=".82">{quotes(lambda a: f"style={chr(34)}{a}:var(--tfg,#D6D4CC){chr(34)}")}</g>'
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
    hero="Feeds, saved pages, and highlights in one private library, on iPhone and Mac. The mark is a closing quotation mark whose second ball is the ember dot: a highlight is a quotation you keep, and kento brings it back.",
    hero_alt="kento app icon: a paper closing quotation mark whose second ball holds a bright ember dot, on a sumi-ink tile",
    hero_shadow="rgba(5,5,5,.35)",
    clear_gradient=("#6F6E69", "#AF3029", "#282726"),
    appear_lead="One mark, four renderings. Light is the default: sumi ink, the colour of the printer's ink, with a paper glyph and the bright ember dot. Dark keeps the night tile and softens the glyph to light grey; the geometry never changes. Tinted is drawn by the system from luminance; the cut-out keeps the dot apart, and the dot stays the brightest element. Clear sits on the wallpaper as glass.",
    light_caption="sumi tile · paper glyph",
    dark_caption="night tile · light-grey glyph",
    sizes_lead="Two balls 56 units apart and a ring with a 20-unit cut-out, so nothing merges as the icon shrinks. Sizes in points, from App Store down to the menu bar.",
    construction=CONSTRUCTION,
    rules=RULES,
    palette_lead="Taken from kafkade's Flexoki colours. kento is the family's one neutral tile: sumi ink (Flexoki base-900, #282726), the colour of the woodblock printer's ink. Paper on sumi reads at 14.5 : 1 and bright ember at 3.4 : 1, so the dot needs no paper; its ring belongs to the quotation mark. brega owns yellow, toku teal, fond olive, ldgr navy, rook blue, and kafkade ember.",
))
