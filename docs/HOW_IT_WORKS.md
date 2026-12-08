# How OpenDerive works

OpenDerive is a desktop handwriting-notes app with a built-in maths tutor. You write on an endless or paged canvas with a pen. OpenDerive groups the ink into lines of working, reads each line, and checks it against the line before. A wrong step gets a red underline and a hint.

Around that core it also has graphs, curve fitting, search across notes, a "chat with your notes" panel, practice-exam generation, auto-titles, and import/export.

This document explains **every feature and the maths, ML and engineering behind it**, precisely enough to re-implement each one in another codebase. The reference implementation is Rust + egui, in `app/src/`. Pointers like `tutor.rs › check_line` are for readers who have the source; the brief does not depend on them.

---

## 0. How to read this

**Audience.** Contributors, and anyone porting OpenDerive features into another app (for example an AI tutoring tool). Every algorithm is given as formulas, constants and language-neutral (Python-like) pseudocode.

**Conventions used throughout**

| Thing | Convention |
|---|---|
| Coordinates | "World" units. A page is **1080 units wide**; a paged sheet is 1440 tall. **y grows downward.** Screen = world × zoom + scroll. |
| Points | `Pt { x, y, p, t }`. `p` is pressure in 0..1, where **0.5 means "no pressure data"**. `t` is epoch milliseconds (float). |
| Time | All timings are milliseconds unless marked otherwise. |
| Randomness | Every "random" step uses a seeded PRNG (xorshift or mulberry32), so results are deterministic and testable. |

**Structure of each section:** *What it does → Algorithm → Constants → Engineering notes → Porting notes / known gaps.* Places where the reference code has a bug or a half-wired feature are flagged **⚠ Gap**, with the fix you should make when porting.

**Design philosophy in one sentence:** *Everything works offline with deterministic engines; an LLM is an optional overlay that improves reading and explanations, never a hard dependency.*

---

## 1. System overview

```
pen input ──► stabilise ──► store Stroke(points, style, colour, width)
                               │
                               ├─► render: pressure-varying outline mesh
                               ├─► shape snap (dwell) / scribble-to-erase (gesture)
                               ▼
                       (1.2 s after pen-up)
                               │
                 segment page ink into "regions" = lines of working
                               │      (union-find clustering + line split)
                               ▼
              for each region, in reading order:
                 read it ── offline $P symbol recogniser ──► "4x+6=26"
                    │     └─ optional vision LLM (PNG of the line) ──► transcription
                 classify line (definition / derivative / equation / expression)
                 check against previous *good* line with the CAS
                    │     (solution sets, numeric equivalence, derivatives)
                 diagnose error (slip / procedural / conceptual, sign-flip search)
                 ──► Verdict { correct?, domain, error_nature, code, hint, explanation }
                               │
                               ▼
              draw marks (wavy underline + ×, optional tick, spinner)
              tap / double-tap / hold ──► popover (hint, explain, "I'm right")
              log mistakes ──► study stats

page.text_content()  (title + typed text + code + graph exprs + recognised ink)
        ├─► hybrid search (BM25 + hashed embeddings) ──► search panel, "ask your notes" RAG chat
        ├─► related-page edges ──► force-directed page map
        ├─► concept detection ──► practice-exam topics, auto-titles, study stats
        └─► LaTeX / PDF / SVG export
```

**Offline-first.** The offline pipeline always runs: the reader, the CAS checker, search, the practice generators and the title heuristic. When an LLM provider is configured, it adds better transcription (vision), written answers for chat, practice questions written from the notes, and titles. If the LLM is unavailable or fails, the offline result stands.

---

## 2. Data model

```
Library {
  shelves: [Shelf]
  templates: [Template]          // user-taught handwriting samples (§3.6)
  settings: Settings
  mistakes: [MistakeLog { at, page_id, domain, code }]
}
Shelf    { id, title, notebooks: [Notebook] }
Notebook { id, title, color: rgb, sections: [Section], trashed, trashed_at, opened }
Section  { id, title, pages: [Page] }
Page {
  id, title, auto_title: bool, paper: Paper,
  elements: [Element],
  verdicts: [Verdict],                 // tutor output, recomputed on every check
  recognized: map<group_key, text>,    // read handwriting, used for search
  created, modified, opened, study_ms, starred, trashed, trashed_at
}
Element { id, x, y, created, modified, kind: one of
  Stroke { pts: [Pt], style: Pen|Pencil|Fountain|Highlighter, color: rgba, width }
  Shape  { kind: Line|Arrow|Rect|Ellipse|Triangle, a, b, c?, color, width }
  Text   { text, size, color, width }
  Graph  { exprs, tables, w, h, three_d, yaw, pitch, xmin, xmax, ymin, ymax }
  Code   { code, lang, w, output }
  Image  { png_b64, w, h, px_w, px_h, pdf_page }
}
Verdict {
  group_key, element_ids, bounds, text, latex,
  correct: true | false | null,        // null = incomplete / can't tell
  domain, error_nature, code, hint, explanation, source
}
Paper = Ruled | RuledNoMargin | Grid | GridUniform | Dotted | Blank
```

| Detail | Value |
|---|---|
| IDs | `(now_ms << 12) XOR atomic_counter`, a 64-bit integer. |
| Stroke bounds | Point bounding box ± width/2. Shapes: ± width. Text: h = lines·size·1.35 + 8. |
| `is_ink()` | What the tutor reads: non-highlighter strokes plus `Line` shapes. Highlighter strokes are never treated as writing. |
| `text_content()` | Title, typed text, code, graph expressions, then the `recognized` values sorted by key. This one string feeds search, chat, practice topics, titles and stats. |
| Page geometry | Width 1080, sheet height 1440, gap between sheets 24. Ruled lines every 36 starting at y = 72; margin line at x = 103. Grid 36 (a heavier line every 5 for "Grid"). Dot radius 1.5. |
| Sheet ratios (page mode) | A4 297/210, Letter 11/8.5, 16:9, 4:3, square. Landscape inverts the ratio. |

---

## 3. Handwriting pipeline

### 3.1 Pen stabilisation (`ink.rs › stabilize`)

**What it does:** removes hand jitter without adding lag to deliberate movement.

Each new raw pointer sample is pulled toward the previous *stored, already smoothed* point. It behaves like a weight on a spring whose stiffness depends on distance.

```
k = (level / 100) * 6 / max(zoom, 0.05)      # level is 0..100; default 35, so k = 2.1/zoom
if prev is None or level <= 0: return raw
d = dist(raw, prev)
if d == 0: return (prev.x, prev.y, prev.p, raw.t)
u = 1 - exp(-d / k)                          # small d → u≈0 (absorb), big d → u≈1 (follow)
c = 1 - exp(-d / (0.7 * k))                  # pressure follows slightly faster
x = prev.x + u * (raw.x - prev.x);  y likewise
p = prev.p + c * (raw.p - prev.p)
t = raw.t
```

**Input handling**
- Pressure is the stylus force, or 0.5 when there is none.
- A point is appended only if it moved more than `0.3 / zoom` (Manhattan distance). Otherwise the last point is **duplicated with a fresh timestamp**. This keeps time flowing while the pen is still, which dwell detection (§3.3) needs.
- On pen-up, consecutive duplicate (x, y) points are removed.
- Strokes are capped at 50,000 points. ⚠ **Gap:** the cap branch still appends a copy of the last point, so it doesn't actually cap. Fix this by simply not appending.

### 3.2 Stroke outline: variable-width ink (`ink.rs › outline`)

**What it does:** turns a centreline into a filled outline whose width varies with pressure, or with speed when there's no pressure, plus optional tapered ends. The technique is from the *perfect-freehand* family.

**Presets** (base preset: thinning 0, smoothing 0.5, streamline 0.5, simulate pressure = no real pressure, no taper)

| Style | thinning | smoothing | streamline | simulate pressure | taper start/end | easing |
|---|---|---|---|---|---|---|
| Pen | 0 | 0.5 | **0.0** | if no real pressure | 0 | – |
| Pencil | 0.1 | 0.9 | 0.4 | never | 0 | – |
| Fountain, stylus (real pressure) | 0.7 | 0.6 | 0.55 | no | 5 / 5 | linear |
| Fountain, mouse | 0.65 | 0.75 | 0.65 | yes | 20 / 20 | cubic |
| Highlighter | 0 | 0.5 | 0.5 | no | 0 | – |

"Real pressure" means at least one point has `p > 0` and `|p − 0.5| > 0.01`. With `thinning == 0`, pressure is forced to 0.5, so the width is constant.

**Algorithm**
```
# 1. streamline: ease toward each new point (lag-based smoothing)
t = 0.15 + (1 - streamline) * 0.85              # streamline 0 → t = 1 (no lag)
pts' = [pts[0]]
for p in pts[1:]:
    q = prev + (p - prev) * t
    if dist(q, prev) > 0.05: append q, accumulate arc length len_i
append the final raw point if it is > 0.05 from the last kept point
total = max(running_length, 1e-4)

# 2. per-point pressure
prev_p = 0.5 if simulate else pts'[0].p
for each point i:
    dir = next - this  (the last point uses this - previous; a single point uses (1,0))
    seg = max(|dir|, 1e-6)
    if simulate:                                 # faster movement → thinner, like real ink
        s  = min(seg / max(size, 0.1), 1)
        rp = 1 - s
        pressure = clamp(prev_p + (rp - prev_p) * (s * 0.275), 0, 1)
    else:
        pressure = clamp(p_i, 0, 1)
    prev_p = pressure

    # 3. radius
    r = size * (0.5 - thinning * (0.5 - pressure))

    # 4. tapers, measured in absolute path length
    ease(v) = 1 - (1 - v)^3 if cubic else v
    if len_i < taper_start:          r *= max(ease(len_i / taper_start), 0.05)
    if total - len_i < taper_end:    r *= max(ease((total - len_i) / taper_end), 0.05)
    r = max(r, 0.25)

    # 5. "smoothing" acts as a minimum sample spacing
    min_dist² = (size * smoothing)² * 0.02       # spacing ≈ 0.141·size·smoothing
    skip the point if it is closer than that to the last kept point (never skip the last point)

    # 6. edges
    n = (-dir.y, dir.x) / seg
    emit (left = p + n*r, right = p - n*r)
```

**Rendering**
- A triangle strip over consecutive edge pairs: triangles (a, a+1, a+2) and (a+1, a+3, a+2).
- Filled circles of the local radius at the first, the last and every second edge, which gives round caps and smooth joins.
- A single-point stroke is a dot of radius width/2.
- Near-black ink (every channel below 60) is drawn in the theme's ink colour, so dark mode works.
- The highlighter is a flat polyline of width `width·zoom·6` at alpha 90/255 (strokes are created with width 3).

### 3.3 Shape snapping (`ink.rs › is_dwelling, recognize_shape, rdp`)

**What it does:** draw a rough shape, hold the pen still for 750 ms, and it becomes a clean line, triangle, rectangle or ellipse.

**Dwell detection**
- Needs at least 6 points.
- Walk backward from the last point while points stay within **6 world units** of it. `oldest` is the earliest timestamp in that run.
- Dwelling = `oldest <= now − 750`.
- Once a shape preview is set, it stays until pen-up. Pen-down clears it.

**Classifier**
```
if len(pts) < 4 or path_len < 30: None
chord = |last - first|
if chord / path_len > 0.92: Line(first, last)
closed = chord < 0.2 * path_len
if not closed: None                        # (an Arrow kind exists but is never produced)
simp = RDP(polyline, eps = 0.06 * path_len);  corners = len(simp) - 1
3 corners   → Triangle(simp[0], simp[1], simp[2])
4–5 corners → Rect(bbox) if |path_len / (2(w+h)) - 1| < 0.2 else Ellipse(bbox)
otherwise   → Ellipse(bbox)
```

RDP is standard Ramer–Douglas–Peucker. Distance to the chord is `|(p−a)×(b−a)| / |b−a|`, and a point is split only if its distance is greater than eps.

**On pen-up:** if a preview exists, the stroke is replaced by a `Shape` element with width `max(pen_width, 2)`, and scribble detection is skipped.

⚠ **Gap (important):** the reference code appends the first point to the end before running RDP. The first and last points are then identical, the chord has zero length, every distance is 0, and RDP returns two points. So **every closed shape becomes an Ellipse**. **Fix:** run RDP on the *open* polyline split at the point farthest from the start, as two halves, then count corners. Also: `settings.shape_snap` is never checked (snapping always runs), and arrows are not implemented.

### 3.4 Scribble to erase (`gestures.rs › scribble_targets`)

**What it does:** scribble back and forth over something to delete it.

```
needs ≥ 8 points; bbox w,h; reject if w < 12 and h < 12
main axis = x if w >= h else y
walk along the main axis with an anchor:
    when |c - anchor| >= 6:                     # ignore wobbles under 6 units
        s = sign(c - anchor)
        if a direction is set and s != direction: reversals += 1
        direction = s; anchor = c
needed = {less: 6, standard: 4, more: 3}[sensitivity]
reject if reversals < needed or path_len < 2.5 * max(w, h)
targets = Stroke/Shape/Text elements whose bbox overlap with the scribble bbox
          ≥ 0.5 · max(target.w,1) · max(target.h,1)
```

On a match, the targets **and the scribble itself** are deleted, with one undo snapshot. This applies to the Pen tool only, when the setting is on (default) and there is no shape preview.

### 3.5 Segmentation: grouping ink into lines of working (`segment.rs`)

**What it does:** turns a page of loose strokes into ordered *regions*, each one line of working (for example `4x + 6 = 26`). This matters more than anything else: the tutor reads and checks one region at a time, and the region's key decides when a line is "new".

**Constants**

| Name | Value | Meaning |
|---|---|---|
| DISTANCE_THRESHOLD | 40 | Base merge distance. |
| MAX_TIME_GAP_MS | 12000 | Gap at which the temporal factor bottoms out (not a hard cut). |
| LINE_Y_THRESHOLD | 70 | Only used in the RANSAC tolerance. |
| HORIZONTAL_WEIGHT / VERTICAL_WEIGHT | 0.5 / 1.2 | Distance weighting: horizontal gaps are cheap, vertical gaps expensive. |
| TEMPORAL_WEIGHT | 0.6 | Minimum temporal factor. |
| TEMPORAL_NEAR_MS | 500 | Gaps at or below this get full allowance. |
| BASELINE_ALIGN / BONUS | 0.4 / ×1.3 | Matching baselines make merging easier. |
| BASELINE_DIVERGE / PENALTY | 1.5 / ×0.6 | Different baselines make merging harder. |
| LOCAL_MARGIN_MIN_HEIGHT | 8 | Below this, use the median height instead. |
| SUBSAMPLE_TARGET_COUNT | 16 | Points per stroke used for distance. |
| Recognition minimums | 8 points, max(w,h) ≥ 15, path ≥ 40 | Smaller regions are dropped. |
| MAX_CLUSTER_ELEMENTS | 10000 | Above this, nothing is segmented. |

**Helpers**
```
adaptive_threshold(h, base) = min(600, max(base, 0.9 * h))

subsample(pts, 16):                 # arc-length resampling
    if len(pts) <= 16: return pts
    step = total_len / 15
    walk the segments carrying leftover distance; emit an interpolated point every `step`
    append the last raw point if it is > 0.1*step from the last emitted point

baseline(stroke):                   # RANSAC line fit, evaluated in the middle
    if < 3 points: None
    decimate with step = ceil(n / 400)
    rng = mulberry32(seed = fnv1a(f"n{len}:{round(x0*1000)},{round(y0*1000)}") or 1)
    tol = max(4, 0.15 * 70) = 10.5
    repeat 50 times:
        pick 2 random points; skip if identical or |dx| < 0.001
        fit y = m x + b; inliers = points with |y - (m x + b)| <= tol
        keep the fit with the most inliers (ties: lower total |residual|)
    if a fit was found: return m * median(inlier x) + b
    else: return the 80th-percentile y          # the lower part of the writing (y is down)
```

**Clustering** (`find_clusters`)
```
items = ink elements (Line shapes become [a, b])
med_h = median bbox height
global_margin = adaptive_threshold(med_h, 40)
for each item: sub = subsample(pts, 16); base = baseline(pts) if ≥ 3 pts

for each pair (i, j):
    # cheap prefilter
    if not (expand(bbox_i, global_margin) intersects bbox_j or expand(bbox_j, global_margin)): continue
    if should_merge(i, j): union(i, j)

should_merge(a, b):
    h = max(h_a, h_b); local = med_h if h < 8 else h
    thr = adaptive_threshold(local, 40)
    dist = min over 16×16 point pairs of sqrt((0.5·dx)² + (1.2·dy)²)
    # temporal factor: strokes written close in time are more likely the same line
    if a.created <= 0 or b.created <= 0: tf = 1
    else:
        g = min(|a.modified - b.created|, |b.modified - a.created|)
        tf = 1 if g <= 500 else 0.6 if g >= 12000 else 1 - 0.4 * (g - 500) / 11500
    w = thr * tf
    # baseline factor
    bf = 1
    if both have baselines:
        r = |base_a - base_b| / w
        bf = 1.3 if r < 0.4 else 0.6 if r > 1.5 else 1
    return dist < w * bf
```
Union-find uses path halving, with no union by rank (fine at these sizes). Clusters are ordered by root.

**Splitting a cluster into lines** (`split_lines`): sort members by top y. Shrink each vertical extent by 12% at the top and bottom. Chain greedily: a stroke joins the current line if its shrunk top ≤ the line's running maximum shrunk bottom; otherwise it starts a new line. Superscripts overlap their base vertically, so they stay on the same line.

**Building regions** (`segment`): for each line compute the union bbox, point count, path length, min `created` and max `modified`. Drop the line if any of these hold: points < 8, max(w, h) < 15, path < 40. The region baseline is the 80th-percentile y. **Reading order:** sort by bbox y, then x.

**Region key** (stable identity for caching AI reads and counting rechecks):
```
key = hex(fnv1a(",".join(hex(id) for id in sorted(member_ids))))
fnv1a: 32-bit FNV-1a over UTF-16 code units (offset 2166136261, prime 16777619)
       — identical to a JS implementation using charCodeAt
```
Adding or removing a stroke changes the key, so the line is treated as new.

### 3.6 Offline handwriting reader: $P point-cloud recogniser (`recognize.rs`)

**What it does:** reads a line of handwritten maths into ASCII such as `4x+6=26` or `x^2`, fully offline. It learns from symbols the user teaches it.

**ML framing:** a **1-nearest-neighbour classifier** over point clouds (the $P recogniser family). There is no training step. "Learning" means adding labelled examples (templates) to the pool.

**Templates.** `Template { label, strokes: [[(x,y)]], user: bool }`.
- 31 built-in templates in unit-box coordinates (y down): `0×2, 1×2, 2×2, 4×2, 5×2, 7×2, x×2, y×2, +×2`, plus one each of `3 6 8 9 ( ) / a c n t z r`. Curves are generated by an arc helper `circle(cx, cy, rx, ry, start, sweep, n)`.
- There are no templates for `- = .` (those are handled by rules) or for `× ÷ √` or fraction bars.

**Preparing a cloud**
```
N = 32
resample(strokes, N):            # $P style: treat all strokes as one path
    I = total_len / (N - 1); accumulate distance across stroke boundaries,
    emit interpolated points (insert them back into the list, as in $P),
    pad with the last point / truncate to N; zero length → N copies of the first point

is_thin(cloud) = min(w,h) / max(w,h) < 0.3     # 1, (, ), /, -
normalize(cloud, stretch):
    if not stretch or bbox ratio < 0.08: scale both axes by max(w,h)   # keep proportions
    else: scale x by w and y by h                                      # stretch to unit box
    (w, h floored at 1e-3); then translate the centroid to (0,0)
prepare(template) → { cloud (stretched), cloud_u (uniform), aspect = (w+0.05)/(h+0.05), nstrokes }
```
Why two normalisations: stretching makes narrow, tall handwriting match square templates, but it destroys the difference between `1`, `(`, `)` and `/`. Thin inputs therefore keep their proportions, so curvature still counts.

**Distance and classification**
```
cloud_distance(A, B, start):            # greedy matching, weighted by match order
    matched = [False]*n; sum = 0
    for k in 0..n-1:
        i = (start + k) % n
        j = nearest unmatched point of B to A[i]
        weight = 1 - k / n
        sum += weight * euclid(A[i], B[j]); matched[j] = True
    return sum
greedy(A, B):
    step = floor(sqrt(n)) = 5
    return min over start in {0,5,…,30} of min(cloud_distance(A,B,start), cloud_distance(B,A,start))

classify(strokes):
    raw = resample(strokes, 32); thin = is_thin(raw)
    cloud = normalize(raw, stretch = not thin)
    aspect_in = (w + 0.05·max(h,1)) / (h + 0.05·max(h,1))     # from raw coordinates
    for each template t:
        d = greedy(cloud, t.cloud_u if thin else t.cloud)
        if t.nstrokes != len(strokes): d *= 1.15               # stroke-count penalty
        d *= 1 + 0.25 * min(|ln(aspect_in / t.aspect)|, 2)     # aspect penalty, ≤ ×1.5
    best = argmin d
    score = clamp(1 - d_best / 12, 0, 1)
```

**Reading a line** (`read_line`)
```
boxes = bbox per stroke
line_h = max(sorted heights[floor(n*3/4)], 8)            # ≈ 75th-percentile stroke height

# group strokes into symbols: sort by left edge, compare with the LAST group only
for stroke s in order of x0:
    ov = max(0, min(right edges) - max(left edges))
    narrow = max(min(widths), 1)
    flat(x) = height(x) < 0.3 * line_h
    centre_inside = centre_x(s) is inside the middle 70% of the group's x-range
    join if ov/narrow > 0.45  or  (flat(s) and flat(group) and ov/narrow > 0.3)  or  centre_inside

# label each symbol
1 stroke and max(w,h) < 0.18·line_h                 → "."  (score 0.9)
1 stroke, h < 0.3·line_h and w > 1.6·h               → "-"  (0.95)
2 strokes, each with h < 0.3·line_h and w > 1.6·h    → "="  (0.95)
else                                                 → classify(strokes)
confidence = mean of the symbol scores
text = assemble(symbols, line_h)
```

**Assembly: superscripts → `^`** (`assemble`)
```
base = None; sup_buffer = []
for symbol s, left to right:
    if base exists:
        bh = max(base.h, 1); mid = base.y0 + bh/2
        is_sup = s.y1 < mid + 0.1·bh and s.y0 < base.y0 - 0.25·bh
                 and s.h < 1.3·max(bh, 0.6·line_h)
                 and s.label not in {-, =, .} and s.x0 > base.x0
    if is_sup: sup_buffer += s.label; continue          # superscripts never become the base
    flush: out += "^c" if len(buffer) == 1 else "^(" + buffer + ")"
    out += s.label
    base = None if s.label in {+ - = ( / .} else s      # ")" can be a base: (x+1)^2
flush at the end
```
The output has no spaces, explicit `*`, subscripts or fractions. Implicit multiplication (`4x`) is left for the CAS parser.

**Teach the reader (online learning).** The user draws a symbol on a 300×220 pad. The live `classify` guess is shown. The user types the true label and saves. A `Template{label, strokes, user: true}` is appended to `Library.templates` and persisted, and the reader is rebuilt with built-in plus user templates. User templates are not weighted, deduplicated or capped. Each one improves future nearest-neighbour matches for that user's handwriting.

**Porting notes**
- This reader is good for neat single-line algebra. Fraction bars, roots, subscripts and dense notation need either a vision LLM (§3.7) or a real recogniser.
- Keep the $P reader as a fallback, and keep "teach" as a cheap personalisation feature.
- A useful upgrade: use the AI transcription as a *label* and auto-add the line's symbols as user templates. This is self-training, which OpenDerive doesn't do yet.

### 3.7 Vision-LLM reading: rasterising a line (`export.rs › rasterize_ink`)

When an AI provider is ready, each region not yet read is rendered to a PNG and sent to a vision model (§4.8).

```
pts = the region's stroke points (shapes contribute endpoints a, b)
bbox = bounds padded by 20 (CAPTURE_PADDING)
scale = clamp(sqrt(72000 / (w*h)), 0.25, 8)      # aim for ~72,000 px² regardless of line size
image size = clamp(w*scale, 8, 2048) × clamp(h*scale, 8, 2048), white RGB
for each segment: draw an anti-aliased capsule, radius r = max(3*scale/2, 1)
    coverage(px) = clamp(r + 0.5 - distance(px, segment), 0, 1); black ink, min-blend
encode as PNG
```
Normalising to a fixed pixel area keeps token cost predictable and gives the model consistent stroke thickness.

---

## 4. The tutor: step checking and feedback

### 4.1 When checking runs

| Constant | Value | Role |
|---|---|---|
| SETTLE_DELAY_MS | 1200 | Wait after pen-up before checking. |
| SETTLE_RETRY_MS | 200 | Repaint/poll interval while waiting. |
| MAX_RECHECKS_PER_GROUP | 12 | Maximum LLM sends per region key. |
| PEN_DOWN_WATCHDOG_MS | 15000 | Declared but unused (⚠ Gap: intended to force a check if the pen never lifts). |

```
on any ink change (pen-up, erase, undo/redo, lasso move/delete/duplicate,
                   text or code box closed):  dirty_at = now
on force events (open page, "Re-check this page", settings change,
                 reader taught, app start):   dirty_at = 0   # run immediately
while the pen moves:                          dirty_at = None  # writing cancels a pending check

each frame:
    if dirty_at is not None:
        due = 0 if dirty_at == 0 else max(pen_up_at, dirty_at) + 1200
        if not pen_down and now >= due: dirty_at = None; run_tutor()
        else: request repaint in 200 ms
```
Every run re-analyses the **whole page**: segment, read, check every line. That's cheap offline. LLM calls are cached per region key, so only new or changed lines are sent.

### 4.2 `run_tutor` flow

```
if recognition disabled: page.verdicts = []; return
verdicts, texts = analyse_page(page, reader, ai_texts[page])         # §4.3–4.7, offline
for v in verdicts where v.correct == false and v.key was not already wrong:
    library.mistakes.append({at: now, page_id, domain: v.domain, code: v.code})
if ai_ready and tutor_enabled:
    context = []
    for region in reading order:
        if region.key not in ai_texts and not in ai_pending and rechecks[key] < 12:
            rechecks[key] += 1
            ai_pending[key] = now
            send_to_llm(rasterize(region), context)                   # async, §4.8
        context.append(ai_texts.get(key) or offline_text(region))
page.verdicts = verdicts; page.recognized = texts
maybe_auto_title()                                                    # §7
```
`tutor_enabled = underline_errors OR show_ticks OR show_thinking`. If every feedback mark is off, no LLM calls are made.

### 4.3 Classifying a line (`tutor.rs › classify_line`)

First all spaces are removed. Then:

| Kind | Pattern | Example |
|---|---|---|
| `Def { name, var, body, prime }` | length > 5; first char lowercase and ≠ `d`; optional `'`; then `(` lowercase-letter `)` `=` body | `f(x)=x^2+3x`, `f'(x)=2x+3` |
| `Deriv { body, var, result }` | starts with `d/d`; var = the next char; split at the **last** `=` | `d/dx(x^3)=3x^2` |
| `Stmt(Statement)` | anything else, via `parse_statement` | `4x+6=26`, `=4x+6`, `2(x+3)+2x` |

If parsing fails, the verdict is `correct = null`, code `INCOMPLETE`, domain `other`, and the previous line is unchanged.

**Domain** (`classify_domain`, on lowercased text):
- contains `d/d`, `f'`, `∫`, `lim` or `dy` → calculus
- else contains `sin`, `cos` or `tan` → trigonometry
- else any letter → algebra
- else → arithmetic

Some check branches override this (derivatives are always calculus; pure numbers are always arithmetic).

### 4.4 The CAS (`cas.rs`)

A small computer-algebra system: parser, evaluator, symbolic differentiation, simplifier and LaTeX/text printers. Correctness checking is mostly **numeric**, which is robust and easy to port. The symbolic parts produce explanations ("the derivative is 3x^2").

**AST**
```
Ex = Num(f64) | Var(name) | Neg(e) | Add(a,b) | Sub(a,b) | Mul(a,b) | Div(a,b) | Pow(a,b)
   | Call(fname, [args]) | Fact(e)
FUNCS = sin cos tan asin acos atan sinh cosh tanh ln log exp sqrt abs sec csc cot floor ceil sign
```

**Tokenizer**

Pre-replacements:

| From | To |
|---|---|
| `×` `·` | `*` |
| `÷` | `/` |
| `−` `–` | `-` |
| `**` | `^` |
| `π` | `pi` |
| `θ` | `theta` |
| `²` / `³` | `^2` / `^3` |
| `√` | `sqrt` |

Then:
- Whitespace and `\` are skipped, so LaTeX like `\frac{a}{b}` or `\cdot` partly parses.
- Numbers are digits and `.`.
- Letter runs: at each position try, in order, FUNCS, `pi`, `theta`, `frac`, `left`, `right`, `cdot`, `times`.
  - `frac`, `left`, `right` are dropped.
  - `cdot` and `times` become `*`.
  - Anything else becomes a **single-letter variable**, so `xy` = x·y.
- Brackets `{ [` → `(` and `} ]` → `)`.

⚠ **Gap:** `sin` is listed before `sinh`, so `sinh` tokenises as `sin`·`h`. Fix: try longer names first.

**Grammar** (recursive descent):
```
expr      := term (('+'|'-') term)*
term      := unary ( '*' unary | '/' unary | <implicit: next token starts an atom> power )*
unary     := '-' unary | '+' unary | power
power     := postfix ('^' unary_pow)?            # right-associative
unary_pow := '-' unary_pow | power
postfix   := atom '!'*
atom      := NUM | FUNC ['^' atom] ( '(' expr (',' expr)* ')' | power )
           | 'pi' | VAR | '(' expr ')' | '|' expr '|'  → abs
```
Consequences, all intentional and matching how students write:
- `2x`, `2(x+3)` and `(x+1)(x-1)` multiply implicitly.
- Implicit multiplication has the **same** precedence as `*` and `/`, left-associative, so `1/2x` = (1/2)·x.
- `sin x^2` = sin(x²), but `sin 2x` = sin(2)·x.
- `sin^2 x` = (sin x)².

**`parse_statement`**: strip a trailing `.`, then split on `=`.
- No `=` → expression only (`rhs = None`).
- Leading `=` → continuation (`=4x+6` means "this equals the previous expression").
- `a=b=c` → lhs = `a`, rhs = `c`. ⚠ Gap: middle parts are ignored. Better: check each adjacent pair.

**Evaluator**
- `e` is Euler's number unless bound. Unknown variables give NaN.
- `log(x)` = log₁₀; `log(a, b)` = ln b / ln a.
- `sec`, `csc`, `cot` are reciprocals.
- `n!` is the product 2..⌊n⌋, NaN if n < 0 or n > 170.

**Symbolic differentiation** (`diff(e, v)`):
- constant → 0; `v` → 1; other variable → 0
- sum and difference rules
- product: `a'b + ab'`
- quotient: `(a'b − ab')/b²`
- `a^c` with c constant: `c·a^(c−1)·a'`
- general power: `a^b·(b'·ln a + b·a'/a)`
- chain rule for sin→cos, cos→−sin, tan→sec², ln→1/u, exp→exp, sqrt→1/(2√u)
- anything else → NaN, which makes the result "can't tell"

**Simplifier** (one bottom-up pass):
- Fold constants.
- `x+0` → x, `0−x` → −x, `x·0` → 0, `x·1` → x, `x^0` → 1, `x^1` → x.
- Put the number first in products; merge nested numeric coefficients (`a·(c·q)` → `(ac)·q`).
- Fold division only when the result is an integer.
- `l + (−r)` → `l − r`; remove double negation.

**Printers**
- Precedence: Add/Sub 1, Mul/Div 2, Neg 3, Pow 4, atom 5. A child is wrapped in parentheses when its precedence is lower than the threshold.
- LaTeX:
  - `\frac{a}{b}`, `{base}^{exp}`, `\sqrt{}`, `\left|…\right|`, `\theta`
  - `\cdot` when the right factor is a number or a number multiplies a negation; otherwise juxtaposition
  - functions as `\sin\left(…\right)`
- Text: the same with `(` `)`.
- `fmt_num`: NaN → "undefined"; near-integers (within 1e-9, |n| < 1e15) print as integers; otherwise 4 decimals with trailing zeros trimmed.

### 4.5 Numeric step-checking primitives

These five functions are the mathematical core of the tutor.

```
sample_envs(vars, n, seed):          # random test points that avoid 0 and huge values
    xorshift64: s ^= s<<13; s ^= s>>7; s ^= s<<17;  rnd() = (s % 10000) / 10000
    each var = 0.3 + rnd()*3.4, then a random sign  → |v| ∈ [0.3, 3.7)

equivalent(a, b):                    # are two expressions identical as functions?
    for env in sample_envs(vars(a) ∪ vars(b), 24, seed=7):
        x, y = eval(a, env), eval(b, env)
        if not finite(x) or not finite(y): continue
        if |x - y| > 1e-6 * (1 + max(|x|, |y|)): return False
    return True if ≥ 3 finite points were compared else None      # None = can't tell

deriv_at(f, v, env):                 # central difference
    h = 1e-5 * (1 + |x|);  (f(x+h) - f(x-h)) / 2h

roots(f, v, lim=1000):               # all real roots on [-lim, lim]
    4000 uniform steps (step 0.5)
    exact zero sample → root
    sign change between finite samples → 80 bisection iterations
    keep the root only if |f(r)| < 1e-6 * (1 + min(|f(left)|, |f(right)|))   # rejects poles
    dedupe consecutive roots within 1e-6

solve(statement) → Unknown | Identity | Empty | Roots([...]):
    no rhs                       → Unknown
    no variables                 → Identity if |l - r| < 1e-9 else Empty
    > 1 variable                 → Unknown
    equivalent(lhs, rhs)         → Identity           # e.g. 2(x+1) = 2x+2
    roots(lhs - rhs) empty       → Empty
    else                         → Roots(sorted)

same_solutions(A, B):
    either Unknown               → None
    Roots vs Roots               → same count and pairwise |p - q| < 1e-4 * (1 + |p|)
    otherwise                    → A == B  (Identity == Identity, Empty == Empty)
```

**Why this works:** a valid algebra step preserves the solution set. Comparing solution sets catches **any** invalid manipulation, not just a list of known error patterns. Random-point evaluation (the Schwartz–Zippel idea) is a cheap, reliable test for expression identity.

**Limits:**
- Single-variable equations only.
- A double root is found only if it lands exactly on the 0.5 grid.
- Roots outside ±1000 are missed.

For production, consider SymPy or another symbolic solver, keeping the numeric check as a cross-check.

### 4.6 The check rules (`tutor.rs › check_line`)

`prev` is the last line judged **not wrong** (§4.7). The hint and explanation strings below are verbatim.

| Current line | Test | Result |
|---|---|---|
| `f'(x) = body`, and `f` was defined earlier on the page | At 16 sample points (seed 3): `want = deriv_at(f)`, `got = eval(body)`. Fail if both are finite and `|want−got| > 1e-3·(1+|want|)`. | OK, calculus. Wrong → **procedural**. Hint: *"Differentiate term by term: multiply by the power, then lower it by one."* Explanation: *"{name}'({var}) should be {simplify(diff(f))}."* |
| `f'(x) = …`, `f` unknown | – | INCOMPLETE |
| `f(x) = …` (definition) | – | Always OK; stored in `defs` for later `f'` lines. |
| `d/dx(body) = result` | `equivalent(simplify(diff(body)), result)` | OK. Wrong → **procedural**. Hint: *"Check each term with the power rule: d/dx xⁿ = n·xⁿ⁻¹."* Explanation: *"The derivative is {d}."* None → INCOMPLETE |
| Expression or `=…` continuation, `prev` is a statement | `equivalent(prev.rhs ?? prev.lhs, cur)` | OK. Wrong → **slip**. Hint: *"This isn't equal to the line above. Expand or simplify again carefully."* |
| Expression with no usable `prev` | – | INCOMPLETE |
| Pure arithmetic (no variables) | `|l−r| < 1e-9·(1+|l|)` | OK (arithmetic). Wrong → **slip** if *near* (`|l−r| ≤ 1`, or `== 10`, or relative error < 10%), else **procedural**. Hint: *"Check the arithmetic: {lhs} is {value}."* |
| Equation, first line of the working | `solve(cur)` | `Empty` → **conceptual**. Hint: *"This equation has no solution. Check how you set it up."* Otherwise OK. |
| Equation after an equation | `same_solutions(solve(prev), solve(cur))` | OK. None → INCOMPLETE. Wrong → run the sign-flip search (§4.7). If it finds a term: **procedural**, hint *"When {term} moves to the other side of =, its sign changes."*, explanation *"Subtract instead of adding: undo +{term} on both sides."* Otherwise **conceptual**, hint *"This step changes the answer. Do the same thing to both sides."*, explanation *"The line above gives {roots}."* |

⚠ **Gaps**
- The first equation in a piece of working is accepted unless it has no real solution. Setting-up errors go unnoticed unless an LLM judges them.
- Multi-variable equations always come out INCOMPLETE.
- The sign-slip explanation always says "Subtract … +term", even when the student subtracted. Generate the wording from the actual sign.

### 4.7 Mistake diagnosis and "last good line"

**Sign-flip search** (`sign_slip`). This catches the most common algebra error: moving a term across `=` without changing its sign.
```
for side in [lhs, rhs] of the current equation:
    ts = flatten top-level +/− into signed terms     # 4x - 6 + 2 → [(+,4x), (−,6), (+,2)]
    if len(ts) < 2: continue
    for each term i:
        flip its sign, rebuild the side, re-solve the equation
        if same_solutions(prev_solutions, new_solutions) == True:
            return term_text(i)                      # "the student forgot to flip this term"
return None
```
The general pattern is worth reusing: **diagnose by search over single-edit "repairs".** If one targeted mutation of the student's line makes it correct, that mutation names the misconception. You can extend it to distributing a factor to only the first term, dividing only one side, or a squaring sign error.

**Error-nature taxonomy**

| Nature | Meaning | Produced by |
|---|---|---|
| slip | Careless: right method, small execution error | Expression not equal to the previous line; arithmetic that is close (off by ≤ 1, exactly 10, or < 10% relative) |
| procedural | Wrong application of a known procedure | Sign-move error; wrong derivative; arithmetic far off |
| conceptual | The idea is wrong; the step changes the problem | Solution set changed (not a sign slip); first equation has no solution |

**Normalisation** (`coerce`)
- An unknown domain becomes `other`.
- If the line is not wrong, nature becomes null.
- A wrong line with a nature outside the taxonomy becomes `conceptual`.

**Verdict-code mapping**
```
correct == null  → INCOMPLETE
correct == true  → OK
correct == false and nature == conceptual → CONCEPTUAL
correct == false otherwise → by domain:
    arithmetic → ARITHMETIC, algebra → ALGEBRA, calculus → CALCULUS, anything else → CONCEPTUAL
```

**Page analysis loop** (`analyse_page`)
```
prev = None; prev_bottom = -inf; defs = {}
for region r in reading order:
    text = ai_texts[r.key] if present else reader.read_line(r).text
    if r.y - prev_bottom > 3 * max(r.h, 40): prev = None     # big vertical gap = new problem
    prev_bottom = r.bottom
    kind = classify_line(text)
    if kind is None: emit INCOMPLETE; continue
    c = check_line(prev, kind, text, defs)
    if kind is a non-prime Def: defs[name] = (var, body)
    emit Verdict(c, code = verdict_code(c))
    if c.correct != False: prev = kind      # ← compare against the last GOOD line
```
**"Last good line"** is a key UX decision. A wrong line never becomes the reference, so one slip doesn't make every later (correct) line look wrong. If the student fixes the mistake on the next line, that line is checked against the last good line and passes.

### 4.8 LLM tutor overlay

**Request** (one per new region; maximum output 800 tokens)

System prompt, verbatim:
```
You are a patient maths tutor reading a student's handwritten line of working. Reply with JSON only: {"description": string, "latex": string, "transcription": string (plain text maths such as 4x+6=26), "correct": true|false|null (null if incomplete), "domain": one of arithmetic|algebra|calculus|geometry|trigonometry|physics|other, "error_nature": slip|procedural|conceptual|null, "hint": a short question that nudges without giving the answer, or null, "explanation": string|null, "next_steps": string|null}. Judge the newest line against the earlier lines given as context. Stay silent (hint null) when correct.
```
User content:
1. An image block (base64 PNG from §3.7).
2. A text block:
```
Earlier lines on the page:
{earlier line texts joined by "\n", or "(no earlier lines)"}

Read the handwriting in the image (the newest line) and judge it.
```
The context is every earlier region's text on the page, in reading order: the AI transcription where known, otherwise the offline read.

**Parsing:** take the substring from the first `{` or `[` to the last `}` or `]` and parse it as JSON. On failure, report the error "reading couldn't be parsed".

**Merging the result** (`poll_ai`)
```
ai_pending.remove(key)
ai_texts[page][key] = value.transcription ?? value.latex ?? ""
run the whole offline analysis again   # the CAS now checks the AI's transcription
then overwrite THIS region's verdict with the AI's judgement:
    correct, domain/error_nature (via coerce), code, hint, explanation, latex, source="claude"
```
On error: show a toast and clear *all* pending keys. The next settle re-sends those keys while each has budget (12 per key). That is the retry mechanism.

⚠ **Gap / design choice to revisit:** only the **transcription** is persisted. The AI's correctness, hint and explanation last until the next tutor run, which recomputes every verdict from the CAS using the stored transcription. In practice the LLM acts as OCR, and its judgement shows only briefly. When porting, decide explicitly between these options:
- (a) The CAS is authoritative and the LLM is OCR plus wording. This is deterministic and can't be argued with.
- (b) Persist the LLM verdict per key, with the CAS as a cross-check. If they disagree, trust the CAS for algebra and the LLM for word problems, geometry and physics.

`description` and `next_steps` are requested but never displayed.

### 4.9 Feedback UI and interaction

**Principle: silent while right.** By default only mistakes are marked. Ticks and the "thinking" ring are opt-in. This avoids constant visual noise and doesn't reward every trivial line.

| Mark | Setting (default) | Drawing |
|---|---|---|
| Wavy underline + × | Error detection (**on**) | Underline at bottom+6 from x−2 to right+2: 25 points, `y += sin(t·3.1)·1.2·zoom`, stroke 2·max(z,0.7), red (222,98,98). × at (right+14, y+10), half-size `4.5·max(z,0.7)`. |
| Tick | Correctness indicators (off) | Polyline (−s,0) → (−0.3s, 0.75s) → (s, −0.8s) at (right+14, y+10), theme accent colour. |
| Spinner | Tutor thinking (off) | Arc of 4.2 rad, radius 6, at (right+18, y+8), one revolution per 1400 ms, shown while the region is pending. |
| INCOMPLETE | – | Nothing is drawn. |

**Ways to ask**

| Gesture | Rule | Opens |
|---|---|---|
| Tap the × | Within 16 units of the × on a wrong line | Popover with the hint |
| Double-tap a line | Second press within 300 ms and 24 px of the first, on a verdict's bounds expanded by 6 | Popover with the hint and explanation |
| Hold on a line | 500 ms without moving more than 8 px (Lasso or Hand tool only) | Popover with the hint and explanation |

⚠ **Gap:** the `hold_to_ask` and `double_tap_ask` settings are never read. Double-tap also fires with the pen tool. Honour the settings, and don't trigger asks from the pen.

**Popover** (anchored right of the line, max width 320)
- Title by verdict:
  - wrong: "Take another look" (red)
  - right: "Looks right" (green)
  - incomplete: "I'm reading this as" (grey)
- Body: the recognised text in monospace (or "(nothing readable)"), then the hint, then the explanation in italics if expanded.
- Buttons for a wrong line:
  - **Explain**: expands in place, if an explanation exists.
  - **I'm right**: tooltip "Tell the tutor this line is correct".
  - **Close**.
- Footer: `{code} · {domain} · read {source}`.

**Override ("I'm right")** sets `correct = true` and code OK on the in-memory verdict. ⚠ **Gap:** it isn't persisted. The next check brings the mark back, nothing is learned, and the mistake-log entry stays. Fix: store overrides per region key (and invalidate when the key changes), and treat an overridden line as a valid `prev`. Optionally feed overrides back as evaluation data or few-shot examples.

**Pedagogy encoded in the design**
- Hints are *nudges or questions*, not answers ("a short question that nudges without giving the answer").
- The explanation is one more click away.
- Feedback is per step, immediate (1.2 s), and silent when right.
- The student can contest a verdict.

### 4.10 Mistake log and study stats

- Each newly wrong region appends `{at, page_id, domain, code}`.
- Stats window:
  - **Hours studied** from `page.study_ms`. Time accrues only while there is input and the gap since the last input is under 5 s, so idle time doesn't count.
  - **Topics you cover most**: concept counts (§6.3).
  - **Where you get stuck most**: the top 6 of `"{domain} ({code})"` from the mistake log.

---

## 5. Practice exams (`practice.rs`, exam UI)

**What it does:** generates an exam from the topics in the current notebook and inserts it as new pages with answer boxes. The tutor then checks the student's handwritten working on those pages, which closes the loop. A worked-solutions page is optional.

### 5.1 Request
- **Topics:** run concept detection (§6.3) on the whole notebook's `text_content`. Keep those in {calculus, algebra, geometry, trigonometry, statistics, physics, numbers}; the default is algebra. The user ticks which ones to include.
- **Question types**, each with a count 0–10 (default: 3 short-answer):
  - `short-answer`
  - `multiple-choice`
  - `multi-select`
  - `true-false`
  - `fill-in-blank`
- **Total marks:** optional, 1–500 (default 100 when ticked).
- **Worked solutions:** on or off.

**Problem schema** (all fields required):
```
Problem { topic, kind, question, options: [string], answer,
          correct_options: [int], solution: [string steps], marks: int }
```

### 5.2 Offline generators (parameterised templates with misconception-based distractors)

RNG: xorshift64 seeded from the clock. `int(lo, hi)`; `nz` re-draws until non-zero; `signed(n)` renders "+ n" or "- |n|".

Each generator returns `{question, answer, wrong[3], steps, claim_true, claim_false, blank}`. **Every distractor corresponds to a specific, common error.** That is the pedagogically valuable part to copy.

| Topic | Problem | Parameters | Distractors (and the misconception behind each) |
|---|---|---|---|
| calculus | Differentiate `f(x) = a xⁿ ± b x` | a∈[2,6], n∈[2,4], b∈±[1,5] | Exponent not lowered; coefficient not multiplied by n; the linear term's derivative written as "+0" |
| calculus | Gradient of y = kx² at x₀ | k, x₀ ∈ [1,4] | k·x₀² (evaluated instead of differentiated); k·x₀ (dropped the 2); answer+2 |
| calculus | Tangent to y = x² at x₀ | x₀ ∈ [1,3] | Missing intercept; slope x₀ instead of 2x₀; intercept sign flipped |
| geometry | Rectangle (x+a) by x with perimeter P; find x | x∈[2,9], a∈[1,6] | x+a (gave the other side); (P+2a)/4 (sign error); P/4 (treated it as a square) |
| geometry | Triangle area | b∈[3,12], h∈[2,10] | bh (forgot ½); b+h; bh/4 |
| trigonometry | Exact value (sin 30, cos 60, tan 45, sin 90, cos 0, sin 0) | table | √3/2, √2/2, 0 or 1 (mixing up the special angles) |
| statistics | Mean of 5 integers in [1,20] | – | mean+1; sum/4 (wrong n); the middle value (confused with the median) |
| physics | v = u + at | u∈[0,10], a∈[1,5], t∈[2,8] | at (forgot u); u+a+t; u·a·t |
| numbers | p% of n | p∈{5..45 step 5}, n∈{20..200 step 10} | 10× the answer (decimal-place error); n − answer; p+n |
| algebra | Solve `ax ± b = c` | a∈[2,9], x∈±[−6,9], b∈±12 | (c+b)/a (moved b the wrong way); c−b (forgot to divide); −x |
| algebra | Factor/solve a monic quadratic with roots p, q | p, q ∈ ±6 | Negated roots (sign error in the factors); only one root; (p+1, q−1) |
| algebra | Expand k(x ± a) | – | kx ± a (distributed to the first term only); x ± ka; kx ± (k+a) |

**Assembling by type.** Topics are cycled round-robin across all requested questions.
- **Multiple choice:** take the 3 distractors and insert the answer at a random index 0–3. The answer is shown as "C (answer)". ⚠ Distractors aren't deduplicated against the answer, so a random draw can produce duplicates. Deduplicate them.
- **Multi-select:** two generated problems give [true₁, true₂, false₁, false₂], rotated randomly. Question: "Select every true statement." The answer is the correct letters.
- **True/false:** pick `claim_true` or `claim_false` at random. The question is "True or false: …".
- **Fill in the blank:** split the `blank` template at its last " (" to get the stem and the answer. The question is "Fill in the blank: {stem}".
- **Short answer:** the question and answer.
- `solution` = the generator's worked steps.

**Marks.** Base marks: short-answer 3, multi-select 2, others 1. To scale to a requested total:
```
for every question except the last: m_i = max(round(base_i * total / sum_base), 1); acc += m_i
last question: max(total - acc, 1)           # the remainder goes to the last question
```

**Answer matching** (`answer_matches`, written but not wired into the UI; ⚠ Gap: use it for auto-marking)
```
normalise: lowercase, strip spaces, "cm²", "m/s"
match if equal, or the written answer is a substring covering ≥ half of the expected answer,
otherwise CAS equivalent() on the parts after the last "="
```

**Exam pages**
- Exam page: header "{n} questions · {total} marks · show each step in your working.", then numbered questions with lettered options A–E and "[marks]" right-aligned. Each question has an answer box: 250 units tall for short-answer, 90 for the other types.
- Optional "worked solutions" page.
- Toast: "Practice exam added. Write your answers in the boxes — the tutor checks your working."

### 5.3 LLM path

Used when an AI provider is ready (maximum output 4000 tokens). System prompt, verbatim:
```
You write practice exam questions from a student's notes. Reply with JSON only: an array of objects {"topic": string, "kind": short-answer|multiple-choice|multi-select|true-false|fill-in-blank, "question": string, "options": [string], "answer": string, "correct_options": [index], "solution": [string steps], "marks": integer}. Use plain-text maths (x^2, sqrt(x)).
```
User text: `"Notes:\n{notebook text, first 12,000 chars}\n\nRequest: {description}"`. The description lists question counts by type, the topics, total marks, whether to include solutions, and the user's custom prompt.

The response is parsed with the same JSON extraction into `[Problem]`. An empty array or a schema mismatch shows the error "No problems returned". There is no offline fallback on error (⚠ add one).

While generating, progress text rotates every 2.5 s: "Gathering your notes…", "Reading your notes…", "Building questions…", "Writing solutions…", "Formatting exam…".

---

## 6. Search, related pages and "Ask your notes"

### 6.1 Document text
Each page's document is `text_content()` (§2). Recognised handwriting is included, so **handwritten notes become searchable** once they have been read.

### 6.2 Lexical: tokenizer and BM25 (`search.rs`)
```
tokens(s):
    lowercase; split on non-alphanumeric (Unicode-aware); drop empty tokens
    drop stop words: the a an of to and is it in for on by with at as be this that are or from we you i
    crude stemmer: for suffix in [ing, ies, es, s, ed]:
        if word ends with suffix and len(word) > len(suffix) + 3: strip it; stop
        # "ies" is stripped, not turned into "y"

BM25(q, d):   k1 = 1.2, b = 0.75
    idf(t)   = ln((N - df + 0.5) / (df + 0.5) + 1)
    score    = Σ_{t in q tokens, duplicates included} idf(t) · f(t,d)·(k1+1)
                                       / (f(t,d) + k1·(1 - b + b·|d| / max(avgdl, 1)))
lex = bm25 / max(max_bm25_over_docs, 1e-6)          # normalise to 0..1
```

### 6.3 Concept detection (topic tagging)
A keyword lexicon. A concept's hit count is the **number of its keywords that occur as substrings** of the lowercased raw text. Concepts are sorted by hits.

| Concept | Keywords |
|---|---|
| calculus | derivative, differentiate, gradient, slope, tangent, integral, limit, rate, d/dx, power rule |
| algebra | equation, solve, linear, expand, factor, simplify, variable, unknown, quadratic |
| geometry | rectangle, triangle, circle, perimeter, area, angle, radius, volume, polygon |
| trigonometry | sin, cos, tan, angle, radian, unit circle, wave, period |
| graphs | graph, plot, curve, axis, parabola, surface, function, intercept |
| physics | velocity, acceleration, force, motion, energy, mass, momentum, displacement |
| statistics | mean, median, variance, probability, data, regression, distribution |
| numbers | fraction, decimal, percent, ratio, integer, prime |
| waves | wave, radial, distance, sin, height, oscillation |
| vectors | vector, magnitude, direction, dot product |
| chemistry | atom, molecule, reaction, bond, element |
| biology | cell, dna, protein, organism, gene |

Concepts drive practice topics, offline titles, study stats, embedding concept dimensions and graph colouring.

### 6.4 Semantic: hashed embeddings (no model needed)
```
EMBED_DIM = 512
embed(text):
    v = zeros(512)
    for token t in tokens(text):
        v[fnv1a(t) % 512] += 1.0                              # word unigram
        for each character trigram g of "#" + t + "#":
            v[fnv1a(g) % 512] += 0.35                         # sub-word: spelling variants, plurals
    for (concept, hits) in concepts_of(text) with hits > 0:
        v[fnv1a("concept:" + concept) % 512] += 1.5 * hits    # synonyms share a dimension
    return v / ‖v‖₂
cosine(a, b) = a · b                                          # already normalised
```
Concept dimensions are what make "slope" find pages about derivatives: both raise the `concept:calculus` dimension. This is a cheap, deterministic stand-in for a learned embedding model. **Swap in a real embedding model** (and a vector index) when porting, if one is available. Keep the same fusion and thresholds as a starting point.

### 6.5 Hybrid fusion
```
sem   = max(0, cosine(embed(query), embed(doc)))
score = 0.5 · lex + 0.5 · sem
keep  hits where lex > 0 or sem > 0.25
sort descending, top 20
snippet = first line containing a query token (≤ 120 chars), else the first non-empty line
```
The search panel shows each hit with "match / words / meaning" percentages (score / lex / sem). It searches on every keystroke.

### 6.6 "Ask your notes": RAG chat
```
hits = search(all pages, question)[:5]
passages = [(title, page text)]                       # each truncated to 1500 chars
context = "".join(f"[{i}] {title}\n{text}\n\n" for i, …)
```
System prompt, verbatim (maximum output 900 tokens):
```
You answer questions about the student's own notes. Use the numbered notes, cite them like [1], and say so when the notes don't cover it. Keep answers short and clear.
```
User text: `"Notes:\n{context}\nQuestion: {question}"`.

**Offline fallback:**
- No hits → "I couldn't find that in your notes."
- Otherwise "From your notes:" followed by `[i] {title} — {snippet}` for the top 3.

### 6.7 Related pages and the page map
- **Related edges:** for each page, the cosine similarity of embeddings to every other page. Keep those ≥ **0.2**, take the top **6**, and store them as undirected edges (a < b); the first score seen wins.
- **Page graph view** has three edge kinds, each with its own style and its own on/off toggle:

  | Kind | Rule | Line style |
  |---|---|---|
  | Structure | Pages next to each other in the same section | solid |
  | Similar | Top 6 neighbours with cosine ≥ a cutoff (default 0.35; slider 0–1) | dashed |
  | Topic | The pages share any concept; weight 0.5 | dotted |

  Node radius is `min(8 + 1.8·degree, 16)`. Nodes can optionally be coloured by first concept. A find box highlights matching nodes with a ring and dims the rest to 40%. Clicking a node opens the page.
- **Force-directed layout**, deterministic with no randomness:
```
init: node i at 200·(cos, sin)(2π i / n)
for it in 0..iters (300 for the related window, 400 for the graph view):
    temp = 30·(1 - it/iters) + 1                                  # cooling schedule
    repulsion, every pair: d² = max(dx²+dy², 1); f = 12000 / d²; push apart by f along the unit vector
    springs, every edge: d = max(|Δ|, 1); f = (d - 140)·0.08·(0.5 + w); pull together
                         (rest length 140; w = 0.9 for structure edges, 0.5 otherwise)
    gravity: disp -= pos·0.02
    move: pos += disp · min(|disp|, temp) / max(|disp|, 1e-3)    # step capped by temperature
```

---

## 7. Auto-titles

**Trigger:** at the end of every tutor run, if the page still has the auto-title flag, its title is "Untitled page", and its body (text content minus the title line) is at least 6 characters.

**LLM path:** sent once, and the flag is cleared immediately so it's never sent again. Maximum output 30 tokens. The result is trimmed and surrounding quotes are removed; errors are ignored. System prompt, verbatim:
```
Give a short title (2-5 words, no quotes) for a page of study notes.
```
User text: `"Section: {section}\nPage content:\n{first 3000 chars}"`.

**Offline heuristic:**
- Take the first line of 4–47 characters that contains a letter.
- If that line has more than 6 words and a concept was detected, use the capitalised concept name (for example "Calculus").
- Otherwise use the line's first 40 characters.

Renaming a page manually clears the flag.

---

## 8. Graphs and curve fitting (`graph.rs`)

Graph blocks are placed on the page and edited in a side panel: expressions with colour, visibility and detected type; the view window; size; data tables with model choice; and a 2D/3D toggle.

### 8.1 Expression classification (checked in this order)
1. Normalise `θ` → `theta`, `≤` / `<=` → `<`, `≥` / `>=` → `>`.
2. `(a, b)`:
   - no variables → **Point**
   - only the variable `t` → **Parametric**
3. Contains `<` or `>`: **Inequality** `lhs − rhs` with a direction.
4. Split at the first `=` (no `=` means `y = …`):
   - `y`, or `f(x)`-style, with no `y` on the right → **Explicit y = f(x)**
   - `x` with no `x` on the right → **Explicit x = g(y)**
   - `r` with only `theta` on the right → **Polar**
   - `z` → **Surface** (3D)
   - otherwise → **Implicit** F(x, y) = lhs − rhs = 0

### 8.2 2D rendering
| Item | Rule |
|---|---|
| Grid step ("nice numbers") | raw = range/8; p = 10^⌊log₁₀ raw⌋; m = raw/p; step = p × (1 if m < 1.5, 2 if m < 3.5, 5 if m < 7.5, else 10). |
| Explicit functions | Sample `max(2·pixel width, 200)` points. **Asymptote break:** start a new polyline when a value is non-finite or `|Δy| > 2·(ymax−ymin)`. Values are clamped to ±3 spans beyond the view. |
| Polar | θ ∈ [0, 4π], 1441 samples. |
| Parametric | t ∈ [−10, 10], 1001 samples. |
| Implicit (**marching squares**) | Evaluate F on a 121×121 grid of corners (120×120 cells) and skip cells with a non-finite corner. An edge is crossed where signs differ, **skipped if \|a−b\| > 1e6** (a pole, not a root). Crossing points are linearly interpolated, `t = a/(a−b)`. Two crossings make one segment; four (a saddle) make two segments, without disambiguation. |
| Inequality | Shade a 70×70 grid of cells where `(F(centre) < 0) == less`, at 18% opacity; then draw the boundary with marching squares. |
| Roots and intersections | For each pair of explicit curves, and each curve against y = 0: scan 600 intervals. A bracket counts on a sign change with both ends finite and `\|Δ\| < 1e3` (which rejects asymptotes). Refine with 50 bisection iterations. Points are marked in gold, and hovering shows `(x, y)`. |

### 8.3 3D surfaces z = f(x, y)
```
mesh 37×37 samples (n = 36 cells); zmin/zmax over every finite z
normalise: u = 2(x - xmin)/(xmax - xmin) - 1;  w likewise for y;  h = 1.2·(z - zmin)/zspan - 0.6
rotate (yaw about vertical, then pitch):
    rx = u cos(yaw) - w sin(yaw);  rz = u sin(yaw) + w cos(yaw)
    ry = h cos(pitch) - rz sin(pitch);  depth = h sin(pitch) + rz cos(pitch)
orthographic projection: screen = centre + (rx·s, -ry·s), s = 0.36·min(w, h)
painter's algorithm: one quad per cell, sorted by the sum of its corner depths (farthest first)
shading: shade = 0.55 + 0.45·(mean z - zmin)/zspan; channel = c·shade + 255·(1 - shade)·0.35
drag: yaw += dx·0.01; pitch = clamp(pitch + dy·0.01, -1.4, 1.4)   (defaults yaw 0.7, pitch 0.55)
```
There is also a 9×9 floor grid at zmin, two box edges and axis labels.

### 8.4 Regression (best-fit curves for data tables)

| Model | Method | k (number of coefficients) |
|---|---|---|
| Linear y = mx + c | Closed-form OLS: d = nΣx² − (Σx)², m = (nΣxy − ΣxΣy)/d, c = (Σy − mΣx)/n | 2 |
| Polynomial, degree 2–6 | Normal equations A[i][j] = Σx^(i+j), b[i] = Σy·xⁱ, solved by **Gaussian elimination with partial pivoting** (treated as singular if \|pivot\| < 1e-14) | d+1 |
| Exponential y = a·e^(bx) | Linear fit on (x, ln y) for y > 0 | 2 |
| Logarithmic y = a·ln x + b | Linear fit on (ln x, y) for x > 0 | 2 |
| Power y = a·x^b | Linear fit on (ln x, ln y) for x, y > 0 | 2 |
| Sine y = a·sin(bx + c) + d | **Gradient descent**, below | 4 |

R² = 1 − SSE/SST, clamped at 0, and 1 if SST = 0. For the log-linearised models, R² is computed in the original space.

**Sine fit by gradient descent** (needs n ≥ 4):
```
init: a = (max y - min y)/2; c = 0; d = mean y
      crossings = number of consecutive pairs straddling the mean; half = crossings/2
      b = 2π·half/span_x if half > 0 else 2π/span_x        # frequency estimate from zero-crossings
repeat 1000 times (lr = 0.01):
    r_i = a sin(b x_i + c) + d - y_i
    g_a = Σ r·sin(...); g_b = Σ r·a·x·cos(...); g_c = Σ r·a·cos(...); g_d = Σ r
    θ -= 0.01 · g / n
wrap c into [0, 2π); if a < 0: a = -a, c += π
```

**Automatic model selection with AICc**
```
for each valid candidate (finite R² and coefficients):
    AICc = n·ln(max(1 - R², 1e-12)) + 2k + 2k(k+1)/(n - k - 1)     # +∞ if n - k - 1 <= 0
best = min AICc
shortlist = candidates with AICc <= best + 2                      # "statistically tied"
choose = shortlist sorted by (k ascending, R² descending)[0]      # parsimony first
label = "auto (<kind>)"
```
The n·ln(1 − R²) term stands in for n·ln(SSE/n), up to a constant, which is valid because SST is the same for every model on the same data. The result: noisy straight-line data gets a line, not a wiggly sextic.

The fit curve is drawn with 301 samples and labelled `"<expr>   R² = 0.xxxx"`.

---

## 9. LLM backends (engineering)

**Provider abstraction:** one `call(cfg, system, content_blocks, max_tokens) -> text | error` function, with four providers.

| Provider | How |
|---|---|
| `claude_code` (default) | Runs the user's signed-in Claude Code CLI, so usage is billed to their Claude plan and OpenDerive never handles tokens. Command: `claude -p --input-format stream-json --output-format stream-json --verbose --system-prompt <system> --disallowed-tools "Bash Edit Write Read Glob Grep WebFetch WebSearch Task NotebookEdit TodoWrite" --strict-mcp-config --no-session-persistence --max-turns 1 [--model <id>]`, run in a temp directory with `ANTHROPIC_API_KEY` removed from the environment. Stdin gets one JSON line, `{"type":"user","message":{"role":"user","content":[…blocks]}}`, and is then closed. Stdout is parsed line by line: `assistant` events add text; the `result` event finishes (an error if `is_error` or subtype ≠ success). |
| `chatgpt` | Runs the signed-in Codex CLI: `codex exec --skip-git-repo-check --ephemeral -s read-only -C <tmp> -o <tmp>/answer.txt [-m <model>] [-i ink-0.png …] "<system>\n\n<text>\nAnswer directly; don't run commands or edit files."`, with `OPENAI_API_KEY` removed. Images are written to temporary PNG files. Success = exit status 0 and a non-empty answer file. |
| `api_key` | `POST https://api.anthropic.com/v1/messages` with headers `x-api-key`, `anthropic-version: 2023-06-01`, `content-type: application/json` and body `{model, max_tokens, system, messages:[{role:"user", content}]}`. The reply is the concatenated `content[].text`. |
| `offline` | No LLM; offline engines only. |

The default model is `claude-sonnet-5-5`; others offered are `claude-opus-5-5`, `claude-haiku-5-5` and `claude-fable-5-2`. Codex models are read from the CLI's model cache.

**Status and login:**
- The CLI is located via an env-var override, then `$PATH`, then the usual install folders.
- Status comes from `claude auth status --json` (logged in, method, email, organisation, subscription) and `codex login status`.
- Logging in opens a terminal running the CLI's login command.
- The status is re-checked when the app regains focus while any provider is still disconnected.

**Concurrency:**
- Every call runs on a background thread and returns over a channel. The UI drains the channel once per frame.
- CLI providers hold a global mutex, so **one request at a time**. Tutor lines queue behind each other.

**Robust JSON:** extract the substring from the first `{` or `[` to the last `}` or `]`, then parse it. This tolerates prose or code fences around the JSON.

**Fallbacks**

| Feature | LLM unavailable | LLM fails |
|---|---|---|
| Tutor | Offline verdicts | Toast; retry on later settles (≤ 12 per line) |
| Chat | Offline snippet answer | Toast only |
| Practice | Offline generators | Toast only (⚠ add an offline fallback) |
| Title | Offline heuristic | Silent |

⚠ **Gaps:**
- No timeouts on any provider. Add them (for example 60 s for the tutor and 120 s for practice), and kill hung CLI processes.
- The `source` label says the AI read *every* line on a page once any line was AI-read. Track it per line.

---

## 10. Supporting engineering

| Area | Design |
|---|---|
| Storage | A single JSON file, `~/Library/Application Support/OpenDerive/library.json` (or `$OPENDERIVE_DATA_DIR/library.json`). **Atomic save:** write `library.json.tmp`, then rename it over the original. If the file fails to parse at load, it is set aside as `library.json.unreadable-<time>` and the sample library opens instead. ⚠ There is no fsync. |
| Autosave | Trailing debounce: any change sets `dirty = now`, and the save runs when `now − dirty > 1500 ms`. The library is also saved on exit. |
| Close guard | On window close, save synchronously and time it. If the save fails or takes more than 4500 ms, cancel the close. The first failure shows a toast. From the second failure on, a dialog asks: "Your latest notes may not be saved. Close this window anyway?" with "Keep open" and "Close anyway". |
| Undo | A per-page stack of full element-list snapshots, at most 100. A new edit clears redo. Both stacks are cleared when the page changes. |
| Trash | Pages and notebooks are soft-deleted with `trashed_at`. They are purged at start-up after `trash_keep_days` (7/14/30/60/90/forever; default 30). |
| Staged export | Chunks of ≤ 4 MiB at strictly ordered offsets, to a staging file in the target folder (`create_new`, 8 KiB buffer). Finish checks that written == declared, then flush, fsync, rename. Any error deletes the staging file. Limits: ≤ 4 GiB declared; ≤ 4 open sessions per owner; sessions idle for 300 s are evicted. |
| Gated import | Checks, in order: extension allow-list on both the given and the canonical path; must be a regular file (no symlinks or devices); the opened handle's device and inode must match the path; size ≤ cap; read through `take(cap+1)` and reject anything longer. Caps: PDF 50 MiB, OneNote 256 MiB, others 100 MiB. |
| PDF import | Rendered with a pure-Rust PDF rasteriser, ≤ 200 pages, at scale `min(1080·1.5 / page_width_pt, 4)`. Each page becomes a blank-paper page with the PNG as a background image (stored as base64) that the user writes on. |
| OneNote import | Section parser. Outlines become Text elements (offsets in half-inch units × 48 px). Ink points are scaled by 0.0378 (0.01 mm at 96 dpi) and stroke width is clamped to 1–12. Pictures are placed in the flow. |
| Goodnotes import | A zip with PDF/image attachments plus `notes/*` ink. Ink decoding: varint-framed schemaless protobuf → blobs starting `bv41`/`bv4-` are LZ4 block streams with shared history, ending at `bv4$` → a "TPL" packed binary with a format string (`vuA(v)A(S(uu))A(S(uuuu))` = pen states, start points, quadratic segments) → strokes, sampling each quadratic Bézier at t = .25/.5/.75/1. The trailer holds RGBA (alpha < 0.95 means highlighter) and a lasso offset. Scale = 1080 / max(max_x·1.05, 612). |
| Export | LaTeX (`amsmath` + `pgfplots`; equations through the CAS LaTeX printer; handwriting as the tutor's read LaTeX; 2D/3D graphs as `\addplot`/`\addplot3`), SVG (stroke outline polygons, shapes, text, graphs), PDF (hand-written PDF 1.4: outline polygons, Helvetica/Courier, 0.5 pt per unit), PNG (screenshot of the visible canvas). ⚠ pgfplots evaluates `sin(x)` in degrees: emit `sin(deg(x))` or set `trig format=rad`. |
| Code blocks | Languages python / javascript / maths / text. Run: `python3 -c` or `node -e`, killed after 10 s, output limited to 40 lines. `maths` evaluates each line with the CAS (`line = value`). "Explain" is an offline per-line description: comment / loop / decision / function / return / output / assignment / expression. |
| Themes | Light, dark, sepia and high-contrast token palettes (app background, sidebar, surfaces, border, three text levels, primary accent, canvas page, ruling, desk). The window chrome follows the theme. |
| Pen buttons | While a stylus barrel button is held (lower = secondary, upper = middle), the tool switches (eraser / lasso / hand / none) and reverts on release. |
| Eraser and lasso | Eraser radius 10/zoom deletes whole strokes. Lasso selects by testing each element's bbox centre against the polygon; elements can be moved, deleted, or duplicated (offset +24, +24). |

---

## 11. Known gaps: fix these when porting

1. **Shape snap:** closed shapes always become ellipses (the RDP chord has zero length). Arrows are not implemented. The `shape_snap` setting is ignored.
2. **Stroke cap:** the 50,000-point cap doesn't stop growth.
3. **LLM verdicts aren't persisted.** Only the transcription survives the next check. Choose a CAS-authoritative or an LLM-authoritative policy explicitly (§4.8).
4. **"I'm right" override** isn't persisted and doesn't affect "last good line" logic.
5. **Settings not consulted:** `hold_to_ask`, `double_tap_ask`, `shape_snap`, `snap_grid`, `align_text`, `palm_rejection`, `finger_draws`, `pinch_zoom`, `invert_images`.
6. **Unused code:** the pen-down watchdog (15 s), the practice generation timeout (120 s) and `answer_matches` (auto-marking) are never used.
7. **CAS:** `sinh`/`cosh`/`tanh` mis-tokenise. In `a=b=c` the middle is ignored. Only single-variable solving. A double root is found only if it lands exactly on the sample grid.
8. **Checker leniency:** the first equation is accepted unless it has no solution. Multi-variable lines come back INCOMPLETE. The sign-slip explanation always says "+term".
9. **Recogniser:** no fraction bars, roots, subscripts, × or ÷. Symbol grouping only compares against the previous group.
10. **Practice:** multiple-choice distractors can duplicate the answer. No offline fallback when the LLM fails.
11. **Engineering:** no LLM timeouts; no fsync on the library save; pgfplots uses degrees; the AI source label is per page, not per line.
12. **Tests:** the CAS, checker, segmenter, recogniser, search and regression have no assertion tests. When porting, write golden tests: the demo working `2(x+3)+2x=26` → `4x+6=26` → `4x=26+6` must flag line 3 as a sign slip on term 6, with the hint "When 6 moves to the other side of =, its sign changes."

---

## 12. Porting guide for an AI tutoring tool

**Modules that stand alone**

| Module | Inputs → outputs | Dependencies |
|---|---|---|
| CAS + step checker (§4.4–4.7) | Line texts → verdicts with hints | None. **Port this first.** |
| Segmenter (§3.5) | Strokes with timestamps → ordered lines | None |
| $P reader + teach (§3.6) | Strokes → ASCII maths | Templates |
| Line rasteriser + vision prompt (§3.7, §4.8) | Strokes → PNG → JSON verdict | LLM |
| Hybrid search + RAG chat (§6) | Page texts → ranked hits, cited answers | Optional embedding model and LLM |
| Practice generators (§5) | Topics → problems with misconception distractors | None (optionally an LLM) |
| Regression + AICc (§8.4) | Points → best model | None |

**Suggested order for a tutoring app**
1. Typed or LaTeX step input → CAS checker → verdict schema and codes → "silent while right" UI with hint-first, explain-on-demand popovers.
2. LLM overlay using the tutor prompt and schema. Decide on CAS vs LLM authority, and cache by line key.
3. Mistake log → study stats → practice exams targeted at the student's most frequent `(domain, code)` pairs. OpenDerive logs these but doesn't yet target practice with them; this is an easy win.
4. Ink: stabilisation → outline → segmentation → rasterise for the vision LLM. Add the $P reader as an offline fallback and personaliser.
5. Search, RAG chat and the related-page map over the student's notes.

**Upgrades to consider:**
- SymPy for symbolic solving (multi-variable, exact roots).
- A real embedding model in place of hashed vectors.
- A modern handwriting model in place of $P.
- Self-training templates from AI transcriptions.
- More single-edit misconception searches beyond sign flips.

---

## 13. Appendix: constants

| Area | Constant | Value |
|---|---|---|
| Page | width / sheet height / gap | 1080 / 1440 / 24 |
| Page | ruled spacing, first line, margin x, grid, dot radius | 36, 72, 103, 36, 1.5 |
| Pen | stabilisation default; k | 35; level/100·6/zoom |
| Pen | minimum move to add a point | 0.3/zoom |
| Pen | simulated-pressure rate | 0.275 |
| Pen | streamline t | 0.15 + 0.85(1 − s) |
| Pen | radius | size·(0.5 − thinning·(0.5 − p)), ≥ 0.25 |
| Pen | maximum points / undo depth | 50,000 / 100 |
| Shape | dwell | 750 ms within 6 units |
| Shape | line / closed / RDP ε / rect tolerance | chord/len > 0.92 / chord < 0.2·len / 0.06·len / ±20% perimeter |
| Scribble | reversals less/standard/more; wobble; path; overlap | 6/4/3; 6; ≥ 2.5×extent; ≥ 50% |
| Segment | base threshold; adaptive | 40; min(600, max(40, 0.9h)) |
| Segment | weights h/v | 0.5 / 1.2 |
| Segment | temporal | full at ≤ 500 ms → 0.6 at ≥ 12,000 ms |
| Segment | RANSAC | 50 tries, tolerance 10.5, decimate to ≤ 400 points |
| Segment | baseline bonus / penalty | r < 0.4 → ×1.3; r > 1.5 → ×0.6 |
| Segment | subsample / minimum region | 16 pts / 8 pts, 15 size, 40 path |
| Segment | line split shrink | 12% top and bottom |
| Reader | resample N / thin ratio / greedy step | 32 / 0.3 / 5 |
| Reader | stroke-count penalty / aspect penalty / score | ×1.15 / ×(1 + 0.25·min(\|ln ratio\|, 2)) / 1 − d/12 |
| Reader | dot / dash / equals rules | < 0.18·line_h / h < 0.3·line_h and w > 1.6h / two dashes |
| Reader | grouping | overlap > 0.45, flat overlap > 0.3, centre in middle 70% |
| Reader | superscript | top above base.y0 − 0.25·bh, bottom above mid + 0.1·bh |
| Raster | padding / target area / scale / max side | 20 / 72,000 px² / 0.25–8 / 2048 |
| Tutor | settle / poll / rechecks / watchdog | 1200 / 200 / 12 / 15,000 (unused) |
| Tutor | new-working gap | > 3·max(h, 40) |
| Tutor | hold / move cancel / double-tap / spinner | 500 ms / 8 px / 300 ms, 24 px / 1400 ms |
| CAS | sample range | \|v\| ∈ [0.3, 3.7) |
| CAS | equivalence | 24 points, relative tolerance 1e-6, ≥ 3 finite |
| CAS | f′ check | 16 points, relative tolerance 1e-3 |
| CAS | roots | ±1000, 4000 steps, 80 bisections, pole check 1e-6 |
| CAS | same solutions | relative tolerance 1e-4 |
| CAS | central difference h | 1e-5·(1+\|x\|) |
| Arithmetic | slip if | \|Δ\| ≤ 1, = 10, or < 10% relative |
| Practice | base marks | short 3, multi-select 2, others 1 |
| Practice | LLM notes cap / maximum output tokens | 12,000 chars / 4000 |
| Search | BM25 k1 / b | 1.2 / 0.75 |
| Search | embedding dimension / unigram / trigram / concept weights | 512 / 1 / 0.35 / 1.5·hits |
| Search | fusion / semantic-only floor / top K | 0.5·lex + 0.5·sem / 0.25 / 20 |
| Related | minimum cosine / neighbours / graph-view cutoff | 0.2 / 6 / 0.35 |
| Layout | repulsion / spring rest / spring k / gravity / temperature | 12000/d² / 140 / 0.08·(0.5+w) / 0.02 / 30→1 |
| Chat | passages / chars each / maximum output tokens | 5 / 1500 / 900 |
| Tutor LLM | maximum output tokens | 800 |
| Title | minimum body / LLM input / maximum output tokens | 6 chars / 3000 chars / 30 |
| Graph | samples / marching grid / inequality grid | max(2·px, 200) / 120 / 70 |
| Graph | polar / parametric | θ ∈ [0, 4π] at 1441 / t ∈ [−10, 10] at 1001 |
| Graph | asymptote break | \|Δy\| > 2·y-span |
| Graph | roots | 600 scan intervals, 50 bisections, \|Δ\| < 1e3 |
| Graph | 3D | 36² mesh, scale 0.36, pitch ±1.4, rotation 0.01/px |
| Regression | sine gradient descent | 1000 iterations, learning rate 0.01 |
| Regression | AICc tie window | 2 |
| Save | autosave debounce / close budget / prompt after | 1500 ms / 4500 ms / 2 failures |
| Export | chunk / total / sessions / idle | 4 MiB / 4 GiB / 4 / 300 s |
| Import | PDF pages / PDF / OneNote / other | 200 / 50 MiB / 256 MiB / 100 MiB |
| Code | run timeout / output lines | 10 s / 40 |
