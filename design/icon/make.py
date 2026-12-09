#!/usr/bin/env python3
"""Generates the OpenDerive icon variants (SVG, 1024 canvas) and a comparison gallery.

Follows ~/projects/open-sourcing/ICON_DESIGN_SYSTEM.md: macOS squircle tile, lit rim, two-stop
colour field, one subject in frosted white, glossy black, iridescent or inset-well material.

    python3 design/icon/make.py          # writes design/icon/variants/*.svg + gallery.html
"""
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "variants")


def squircle(cx=512, cy=512, a=412, n=5.0, steps=240):
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        x = cx + a * math.copysign(abs(c) ** (2 / n), c)
        y = cy + a * math.copysign(abs(s) ** (2 / n), s)
        pts.append(f"{x:.1f} {y:.1f}")
    return "M" + " L".join(pts) + "Z"


SQ = squircle()
FULL = 'filterUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024"'


def lin(id, stops, x1=0, y1=0, x2=0, y2=1):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"{"" if a is None else f" stop-opacity=\"{a}\""}/>' for o, c, a in stops)
    return f'<linearGradient id="{id}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{s}</linearGradient>'


def frost(id, tint, shade_opacity=0.35, glow=0.45):
    """Frosted white: tinted shade inside the bottom edge, faint white glow outside."""
    return f'''<filter id="{id}" {FULL}>
  <feComponentTransfer in="SourceAlpha" result="inv"><feFuncA type="table" tableValues="1 0"/></feComponentTransfer>
  <feOffset in="inv" dy="-16"/><feGaussianBlur stdDeviation="14" result="o"/>
  <feFlood flood-color="{tint}" flood-opacity="{shade_opacity}"/><feComposite in2="o" operator="in"/>
  <feComposite in2="SourceAlpha" operator="in" result="shade"/>
  <feGaussianBlur in="SourceAlpha" stdDeviation="12" result="g"/>
  <feFlood flood-color="#FFFFFF" flood-opacity="{glow}"/><feComposite in2="g" operator="in" result="glow"/>
  <feOffset in="SourceAlpha" dy="14"/><feGaussianBlur stdDeviation="16" result="d"/>
  <feFlood flood-color="{tint}" flood-opacity=".28"/><feComposite in2="d" operator="in" result="drop"/>
  <feMerge><feMergeNode in="drop"/><feMergeNode in="glow"/><feMergeNode in="SourceGraphic"/><feMergeNode in="shade"/></feMerge>
</filter>'''


def gloss(id, rim, drop="#2A1560"):
    """Glossy black: coloured specular rim along the top edge, soft tinted drop."""
    return f'''<filter id="{id}" {FULL}>
  <feComponentTransfer in="SourceAlpha" result="inv"><feFuncA type="table" tableValues="1 0"/></feComponentTransfer>
  <feOffset in="inv" dy="12"/><feGaussianBlur stdDeviation="8" result="o"/>
  <feFlood flood-color="{rim}" flood-opacity=".9"/><feComposite in2="o" operator="in"/>
  <feComposite in2="SourceAlpha" operator="in" result="rim"/>
  <feOffset in="SourceAlpha" dy="18"/><feGaussianBlur stdDeviation="18" result="d"/>
  <feFlood flood-color="{drop}" flood-opacity=".45"/><feComposite in2="d" operator="in" result="drop"/>
  <feMerge><feMergeNode in="drop"/><feMergeNode in="SourceGraphic"/><feMergeNode in="rim"/></feMerge>
</filter>'''


def shadow(id, color="#000", dy=10, blur=12, opacity=0.35):
    return f'''<filter id="{id}" {FULL}><feDropShadow dx="0" dy="{dy}" stdDeviation="{blur}" flood-color="{color}" flood-opacity="{opacity}"/></filter>'''


def inset(id, opacity=0.55):
    return f'''<filter id="{id}" {FULL}>
  <feComponentTransfer in="SourceAlpha" result="inv"><feFuncA type="table" tableValues="1 0"/></feComponentTransfer>
  <feOffset in="inv" dy="10"/><feGaussianBlur stdDeviation="12" result="o"/>
  <feFlood flood-color="#000" flood-opacity="{opacity}"/><feComposite in2="o" operator="in"/>
  <feComposite in2="SourceAlpha" operator="in" result="in"/>
  <feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="in"/></feMerge>
</filter>'''


def tile(bg, defs, body, under=""):
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
<defs>
<clipPath id="tile"><path d="{SQ}"/></clipPath>
<filter id="tileShadow" {FULL}><feDropShadow dx="0" dy="26" stdDeviation="22" flood-opacity=".2"/><feDropShadow dx="0" dy="9" stdDeviation="8" flood-opacity=".26"/></filter>
<linearGradient id="rimLight" gradientUnits="userSpaceOnUse" x1="0" y1="100" x2="0" y2="924"><stop offset="0" stop-color="#fff" stop-opacity=".8"/><stop offset=".55" stop-color="#fff" stop-opacity="0"/></linearGradient>
<linearGradient id="rimDark" gradientUnits="userSpaceOnUse" x1="0" y1="100" x2="0" y2="924"><stop offset=".45" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".3"/></linearGradient>
<radialGradient id="sheen" gradientUnits="userSpaceOnUse" cx="512" cy="40" r="620"><stop offset="0" stop-color="#fff" stop-opacity=".16"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>
{defs}
</defs>
<path d="{SQ}" fill="{bg}" filter="url(#tileShadow)"/>
<g clip-path="url(#tile)">
{under}
{body}
<rect x="0" y="0" width="1024" height="1024" fill="url(#sheen)"/>
<path d="{SQ}" fill="none" stroke="url(#rimLight)" stroke-width="9"/>
<path d="{SQ}" fill="none" stroke="url(#rimDark)" stroke-width="9"/>
</g>
</svg>
'''


# A fountain-pen nib: round shoulders, tapering to a point at the bottom.
NIB = "M512 214C664 214 734 302 734 424C734 548 660 646 566 766L512 846L458 766C364 646 290 548 290 424C290 302 360 214 512 214Z"
# The partial-derivative sign as one stroke path: a bowl, then a stem that curls up and over.
PARTIAL_BOWL = (474, 660, 146, 128)  # cx, cy, rx, ry
PARTIAL_STEM = "M618 650C648 470 640 320 520 296C448 282 392 306 360 350"


def partial(stroke, width, extra=""):
    cx, cy, rx, ry = PARTIAL_BOWL
    return (f'<g fill="none" stroke="{stroke}" stroke-width="{width}" stroke-linecap="round" {extra}>'
            f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}"/><path d="{PARTIAL_STEM}"/></g>')


V = []


def variant(slug, title, family, palette, note):
    def wrap(fn):
        V.append(dict(slug=slug, title=title, family=family, palette=palette, note=note, svg=fn()))
        return fn
    return wrap


@variant("nib-buddy", "Nib Buddy", "Character", "lavender",
         "A glossy black pen nib with two eyes. The slit and breather hole read as a little mouth.")
def _():
    defs = lin("bg", [(0, "#ECE5FF", None), (1, "#A68AFF", None)]) + lin("ink", [(0, "#1E1734", None), (.55, "#09080F", None), (1, "#2B1E55", None)]) + gloss("g", "#CDB9FF")
    body = f'''<path d="{NIB}" fill="url(#ink)" filter="url(#g)"/>
<path d="M512 840L512 676" stroke="#B49BFF" stroke-width="14" stroke-linecap="round"/>
<circle cx="512" cy="660" r="21" fill="#B49BFF"/>
<ellipse cx="438" cy="452" rx="40" ry="58" fill="#fff"/><ellipse cx="586" cy="452" rx="40" ry="58" fill="#fff"/>'''
    return tile("url(#bg)", defs, body)


@variant("graduate", "Graduate", "Character", "ice",
         "A frosted-white blob peeking up from the bottom in a mortarboard, eyes closed and content.")
def _():
    defs = (lin("bg", [(0, "#D6F0FF", None), (1, "#3D86FF", None)]) + lin("fw", [(0, "#FFFFFF", None), (1, "#EAF3FF", None)])
            + lin("cap", [(0, "#24345F", None), (1, "#101A36", None)]) + frost("f", "#2E6BE6") + gloss("g", "#8FB4FF", "#0B2A6B"))
    body = '''<ellipse cx="500" cy="930" rx="350" ry="330" fill="url(#fw)" filter="url(#f)"/>
<g filter="url(#g)">
  <path d="M398 548C398 530 626 530 626 548L618 640C578 660 446 660 406 640Z" fill="url(#cap)"/>
  <path d="M512 430L742 516L512 602L282 516Z" fill="url(#cap)"/>
</g>
<path d="M512 516L700 548L706 640" fill="none" stroke="#FFD60A" stroke-width="12" stroke-linecap="round" stroke-linejoin="round"/>
<path d="M694 632l12 66 14-66z" fill="#FFD60A"/><circle cx="512" cy="516" r="16" fill="#FFD60A"/>
<g fill="none" stroke="#2A5BD7" stroke-width="18" stroke-linecap="round">
  <path d="M396 770q32 30 64 0"/><path d="M552 770q32 30 64 0"/>
</g>
<g fill="#7FB2FF" opacity=".45"><ellipse cx="380" cy="818" rx="30" ry="16"/><ellipse cx="634" cy="818" rx="30" ry="16"/></g>'''
    return tile("url(#bg)", defs, body)


@variant("graduate-green", "Graduate (green)", "Character", "green",
         "Graduate retinted for OpenDerive's own accent: the same blob and mortarboard on a #4A5D4E field.")
def _():
    defs = (lin("bg", [(0, "#5E7463", None), (1, "#3B4B3F", None)]) + lin("fw", [(0, "#FFFFFF", None), (1, "#EEF4EF", None)])
            + lin("cap", [(0, "#27322B", None), (1, "#0F1612", None)]) + frost("f", "#2C4433") + gloss("g", "#B7CCBB", "#1A261E"))
    body = '''<ellipse cx="500" cy="930" rx="350" ry="330" fill="url(#fw)" filter="url(#f)"/>
<g filter="url(#g)">
  <path d="M398 548C398 530 626 530 626 548L618 640C578 660 446 660 406 640Z" fill="url(#cap)"/>
  <path d="M512 430L742 516L512 602L282 516Z" fill="url(#cap)"/>
</g>
<path d="M512 516L700 548L706 640" fill="none" stroke="#FFD60A" stroke-width="12" stroke-linecap="round" stroke-linejoin="round"/>
<path d="M694 632l12 66 14-66z" fill="#FFD60A"/><circle cx="512" cy="516" r="16" fill="#FFD60A"/>
<g fill="none" stroke="#3D5644" stroke-width="18" stroke-linecap="round">
  <path d="M396 770q32 30 64 0"/><path d="M552 770q32 30 64 0"/>
</g>
<g fill="#9CB9A2" opacity=".45"><ellipse cx="380" cy="818" rx="30" ry="16"/><ellipse cx="634" cy="818" rx="30" ry="16"/></g>'''
    return tile("url(#bg)", defs, body)


@variant("partial-pal", "Partial Pal", "Character", "orchid",
         "A sticker-style mascot whose silhouette is the ∂ sign: a round head with a curled quiff.")
def _():
    defs = lin("bg", [(0, "#DCC0FF", None), (1, "#9433FF", None)], 0, 0, 1, 1) + lin("fw", [(0, "#FFFFFF", None), (1, "#ECE6FF", None)]) + shadow("s", "#3A0F7A", 16, 18, .45)
    head = '<circle cx="490" cy="626" r="196"/><path d="M630 540C670 400 620 300 520 290C470 286 440 300 420 320" fill="none" stroke-width="78" stroke-linecap="round"/>'
    body = f'''<g transform="rotate(-6 512 560)" filter="url(#s)">
  <g fill="#120A1F" stroke="#120A1F" stroke-width="56" stroke-linejoin="round">{head.replace('stroke-width="78"', 'stroke-width="134"')}</g>
  <g fill="url(#fw)" stroke="url(#fw)">{head}</g>
  <ellipse cx="420" cy="630" rx="34" ry="50" fill="#120A1F"/><ellipse cx="552" cy="630" rx="34" ry="50" fill="#120A1F"/>
  <path d="M470 712q20 16 40 0" fill="none" stroke="#120A1F" stroke-width="14" stroke-linecap="round"/>
</g>'''
    return tile("url(#bg)", defs, body)


@variant("frost-partial", "Frost ∂", "Glyph", "ice",
         "The partial-derivative sign in frosted white on an ice-blue field.")
def _():
    defs = lin("bg", [(0, "#CFEAFF", None), (1, "#2F6DF6", None)], 0, 0, .6, 1) + lin("fw", [(0, "#FFFFFF", None), (1, "#E7F0FF", None)]) + frost("f", "#1D4FD0", .4, .5)
    return tile("url(#bg)", defs, partial("url(#fw)", 96, 'filter="url(#f)"'))


@variant("nib-check", "Nib Check", "Glyph", "aurora",
         "A white nib with a check mark cut through it, over a warm-to-cool aurora.")
def _():
    defs = ('<filter id="blur" ' + FULL + '><feGaussianBlur stdDeviation="90"/></filter>'
            + lin("fw", [(0, "#FFFFFF", None), (1, "#EEE8FF", None)]) + frost("f", "#5B2BD6", .3, .35)
            + '<mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024"><rect width="1024" height="1024" fill="#fff"/>'
              '<path d="M392 532L478 612L640 430" fill="none" stroke="#000" stroke-width="58" stroke-linecap="round" stroke-linejoin="round"/>'
              '<path d="M326 798L372 724" stroke="#000" stroke-width="18" stroke-linecap="round"/></mask>')
    under = '''<rect width="1024" height="1024" fill="#07060B"/>
<g filter="url(#blur)"><circle cx="170" cy="860" r="300" fill="#FF3B1F"/><circle cx="330" cy="1000" r="240" fill="#FFB000"/>
<circle cx="900" cy="180" r="300" fill="#2F5BFF"/><circle cx="880" cy="640" r="230" fill="#B35CFF"/></g>'''
    body = f'''<g mask="url(#m)" filter="url(#f)"><g transform="translate(512 500) rotate(32) scale(1.08) translate(-512 -520)"><path d="{NIB}" fill="url(#fw)"/></g></g>'''
    return tile("#07060B", defs, body, under)


@variant("pearl-partial", "Pearl ∂", "Glyph", "ink",
         "An iridescent ∂ stroke on near-black, with a warm glow in one corner.")
def _():
    defs = ('<linearGradient id="ir" gradientUnits="userSpaceOnUse" x1="330" y1="280" x2="660" y2="800"><stop offset="0" stop-color="#BFE3FF"/><stop offset=".5" stop-color="#F4ECFF"/><stop offset="1" stop-color="#FFC9A3"/></linearGradient>'
            + '<radialGradient id="warm" gradientUnits="userSpaceOnUse" cx="930" cy="90" r="560"><stop offset="0" stop-color="#7A3A12" stop-opacity=".9"/><stop offset="1" stop-color="#7A3A12" stop-opacity="0"/></radialGradient>'
            + shadow("s", "#000", 12, 14, .6))
    under = '<rect width="1024" height="1024" fill="#0B0B0E"/><rect width="1024" height="1024" fill="url(#warm)"/>'
    body = partial("url(#ir)", 88, 'filter="url(#s)"') + partial("#fff", 6, 'opacity=".45"')
    return tile("#0B0B0E", defs, body, under)


@variant("steps", "Checked Steps", "Object", "graphite",
         "A slate inset in graphite holding three lines of working: two ticked, one underlined in red.")
def _():
    defs = (lin("bg", [(0, "#41444C", None), (1, "#1C1D22", None)]) + lin("slate", [(0, "#17181C", None), (1, "#202227", None)])
            + inset("in") + shadow("s", "#000", 6, 6, .45))
    rows = [(380, 560, "ok"), (512, 640, "ok"), (644, 520, "bad")]
    marks = ""
    for y, w, kind in rows:
        marks += f'<rect x="270" y="{y - 26}" width="{w - 270}" height="52" rx="26" fill="#F3F4F8" opacity=".92" filter="url(#s)"/>'
        if kind == "ok":
            marks += f'<path d="M660 {y}l34 32 70-74" fill="none" stroke="#34C759" stroke-width="34" stroke-linecap="round" stroke-linejoin="round" filter="url(#s)"/>'
        else:
            marks += f'<path d="M270 {y + 60}q31-24 62 0t62 0 62 0 62 0 62 0" fill="none" stroke="#FF453A" stroke-width="16" stroke-linecap="round"/>'
            marks += f'<path d="M668 {y - 30}l64 64m0-64l-64 64" fill="none" stroke="#FF453A" stroke-width="32" stroke-linecap="round" filter="url(#s)"/>'
    body = f'''<rect x="196" y="250" width="632" height="530" rx="96" fill="url(#slate)" filter="url(#in)"/>
<rect x="196" y="252" width="632" height="530" rx="96" fill="none" stroke="#fff" stroke-opacity=".08" stroke-width="3"/>
{marks}'''
    return tile("url(#bg)", defs, body)


@variant("glass-page", "Glass Page", "Object", "night",
         "A frosted sheet with a line of handwriting and a green check badge, over a soft evening sky.")
def _():
    defs = (lin("bg", [(0, "#B9C6FF", None), (1, "#4E47E8", None)]) + lin("pg", [(0, "#FFFFFF", .96), (1, "#EEF0FF", .9)])
            + frost("f", "#3A2FC0", .3, .4) + shadow("s", "#1A1080", 12, 14, .45) + lin("ok", [(0, "#4BE07A", None), (1, "#22A84A", None)])
            + '<filter id="cloud" ' + FULL + '><feGaussianBlur stdDeviation="40"/></filter>')
    under = '<g filter="url(#cloud)" fill="#fff" opacity=".35"><ellipse cx="260" cy="940" rx="260" ry="90"/><ellipse cx="760" cy="960" rx="300" ry="100"/></g>'
    ink = 'fill="none" stroke="#28307A" stroke-width="18" stroke-linecap="round" stroke-linejoin="round"'
    body = f'''<g transform="rotate(-8 512 512)">
  <rect x="300" y="236" width="420" height="540" rx="48" fill="url(#pg)" filter="url(#f)"/>
  <g stroke="#B7BEEB" stroke-width="5"><path d="M352 400H668"/><path d="M352 500H668"/><path d="M352 600H668"/></g>
  <path d="M362 382c20-46 40-46 52 0s30 40 48-4" {ink}/><path d="M492 360v40M472 380h40" {ink}/><path d="M540 384c10-30 46-30 50 0s-40 26-46 0" {ink}/>
  <path d="M366 484q24-30 48 0M440 470h44M440 494h44M512 486c14-28 40-28 44 0s-36 22-40-2" {ink}/>
</g>
<g filter="url(#s)"><circle cx="680" cy="694" r="104" fill="url(#ok)"/>
<path d="M630 696l36 34 70-76" fill="none" stroke="#fff" stroke-width="30" stroke-linecap="round" stroke-linejoin="round"/></g>'''
    return tile("url(#bg)", defs, body, under)


GALLERY = """<!doctype html><html><head><meta charset="utf-8"><title>OpenDerive icon variants</title>
<style>
:root{{font:15px/1.45 -apple-system,BlinkMacSystemFont,sans-serif;color:#e9e9ee;background:#0d0d10}}
body{{margin:0;padding:40px 48px 80px}}
h1{{font-size:28px;margin:0 0 4px}} p.lead{{color:#9b9ba6;margin:0 0 32px;max-width:900px}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(520px,1fr));gap:28px}}
.card{{background:#17171c;border:1px solid #26262d;border-radius:22px;padding:24px}}
.card h2{{font-size:19px;margin:0}} .tag{{display:inline-block;font-size:12px;color:#c9c9d6;background:#26262e;border-radius:99px;padding:2px 10px;margin:6px 6px 0 0}}
.card p{{color:#a7a7b3;margin:10px 0 16px}}
.row{{display:flex;align-items:flex-end;gap:18px}}
.big{{width:256px;height:256px}}
.sizes{{display:flex;align-items:flex-end;gap:14px}}
.dock{{display:flex;align-items:center;gap:14px;margin-top:18px;padding:12px 18px;border-radius:24px}}
.dock.light{{background:linear-gradient(135deg,#f3e8ff,#d7e6ff 60%,#fde7d6)}}
.dock.dark{{background:linear-gradient(135deg,#1d1b2e,#0e1726 60%,#26150f)}}
.dock .slot{{width:64px;height:64px;border-radius:15px;background:rgba(255,255,255,.18)}}
.dock.dark .slot{{background:rgba(255,255,255,.08)}}
.num{{font:700 13px ui-monospace,monospace;color:#7d7d8a}}
.wall{{display:grid;grid-template-columns:repeat(4,1fr);gap:24px;margin:8px 0 40px;padding:28px;border-radius:22px;background:#000}}
.wall img{{width:100%}}
</style></head><body>
<h1>OpenDerive: icon variants</h1>
<p class="lead">Drawn to <code>~/projects/open-sourcing/ICON_DESIGN_SYSTEM.md</code> (Katya's style). Every one is original, generated from <code>design/icon/make.py</code>.
Each card shows the icon at 256, 64, 32 and 16&nbsp;px and in a light and a dark Dock. Tell Claude the number you want, or mix and match (e.g. "3, but in the ice palette").</p>
<div class="wall">{wall}</div>
<div class="grid">{cards}</div>
</body></html>"""

CARD = """<div class="card"><span class="num">#{n}</span><h2>{title}</h2>
<span class="tag">{family}</span><span class="tag">{palette}</span><p>{note}</p>
<div class="row"><img class="big" src="variants/{slug}.svg"><div class="sizes">
<img src="variants/{slug}.svg" width="64"><img src="variants/{slug}.svg" width="32"><img src="variants/{slug}.svg" width="16"></div></div>
<div class="dock light"><div class="slot"></div><img src="variants/{slug}.svg" width="64"><div class="slot"></div><div class="slot"></div></div>
<div class="dock dark"><div class="slot"></div><img src="variants/{slug}.svg" width="64"><div class="slot"></div><div class="slot"></div></div>
</div>"""

if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for v in V:
        with open(os.path.join(OUT, v["slug"] + ".svg"), "w") as f:
            f.write(v["svg"])
    cards = "".join(CARD.format(n=i + 1, **v) for i, v in enumerate(V))
    wall = "".join(f'<img src="variants/{v["slug"]}.svg" title="#{i + 1} {v["title"]}">' for i, v in enumerate(V))
    with open(os.path.join(HERE, "gallery.html"), "w") as f:
        f.write(GALLERY.format(cards=cards, wall=wall))
    print(f"{len(V)} variants -> {OUT}")
