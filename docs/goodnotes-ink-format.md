# The Goodnotes ink format

How OpenDerive reads handwriting out of `.goodnotes` files (`app/src/goodnotes_ink.rs`), so notes written in Goodnotes import as real ink.

This comes from community reverse engineering, mainly the `parser-for-goodnotes` wiki. It is not an official spec, and some fields are marked speculative there.

### Container

A `.goodnotes` file is a ZIP. The `.pb` index files hold length-prefixed protobuf messages, varint-framed with no schema. Stroke records live under `notes/`. Within a record, the stroke field's bytes are an Apple-framed LZ4 stream followed by a protobuf trailer.

### Apple LZ4 framing

```
"bv41" | u32le uncompressed_size | u32le stored_size | LZ4 raw block (stored_size bytes)
"bv4-" | u32le size | u32le size | uncompressed bytes          (stored block)
...more blocks...
"bv4$"                                                         (end of stream)
[protobuf trailer bytes]                                       (NOT padding)
```

Each `bv41` block is a standard raw LZ4 block, not the LZ4 frame format:

- The token's high nibble is the literal length and its low nibble is the match length.
- A nibble of 15 is extended by the following bytes, until one is below 255.
- The match offset is a u16le, and the match length gets +4.
- History carries across blocks within a 64 KB window.

In python-lz4, call `lz4.block.decompress(block, uncompressed_size=N)` on each block. Passing the whole stream, headers included, is what tripped up early attempts.

### Decompressed payload: TPL image (Troy Hanson's tpl serializer)

```
off 0   "tpl"
off 3   flags (bit0 = big-endian; Goodnotes = 0 → little-endian)
off 4   u32le image_size  (== decompressed length)
off 8   format string, NUL-terminated
...     packed values per format string
```

| Code | Type |
|---|---|
| `c` | int8 |
| `j` / `v` | int16 / uint16 |
| `i` / `u` | int32 / uint32 (Goodnotes stores float32 bits in `u`) |
| `I` / `U` | int64 / uint64 |
| `f` | float64 |
| `s` | u32 length + UTF-8 bytes |
| `A(...)` | u32 count, then that many elements |
| `S(...)` | fixed tuple |

### Stroke descriptors seen in the wild

- **`vuA(v)A(S(uu))A(S(uuuu))vA(f)`** (classic):
  - `values[2]` is the pen-state array: 0 means a pen-up group break, 1 means continuation.
  - `values[3]` is the start point (x₀, y₀).
  - `values[4]` is an array of segments (x₁, y₁, x₂, y₂), probably Bézier control/end pairs.
  - All `u` values are reinterpreted as IEEE-754 float32.
- **`vuA(v)A(S(uuuuu))A(S(uuuuuuuuuuu))`**: 5-tuple points (x, y, ?, ?, p) plus 11-tuple detail records that include pressures p₁ and p₂.
- **Pressure-dense variants**:
  - 3-tuple: (x, y, p)
  - 5-tuple: (x, y, p, width, angle), used for brush strokes
  - 6-tuple: (x₁, y₁, x₂, y₂, p₁, p₂)
- **Eraser-cut strokes** (`vA(v)A(u)A(u)A(v)A(v)...`, "v9"): stored as CoreGraphics path command streams (MoveTo, CubicTo, ArcTo), with separate pools for points, control points, and arc parameters. These are filled outlines, not centerline-plus-pressure.

### Trailer after `bv4$`

```
field 4  (LEN)  color
  1 fixed32 float  R  [0,1]
  2 fixed32 float  G
  3 fixed32 float  B
  4 fixed32 float  A  (absent → 1.0; <~0.95 ⇒ highlighter)
field 6  (LEN)  lasso translation
  1 fixed32 float  dx
  2 fixed32 float  dy
```

Moving a stroke with the lasso doesn't rewrite the TPL points. It only sets field 6, so render each point at (x + dx, y + dy). Page coordinates need scaling against the PDF MediaBox; the parser uses a 132/72 DPI ratio.

### Annotated real bytes

This sample comes from the r/RELounge GoodNotes 5 thread.

```
DF 04                      varint record length (607)
62 76 34 31                "bv41"
8F 02 00 00                uncompressed = 655
4F 02 00 00                stored       = 591
F3 06 74 70 6C 00 8F 02 …  LZ4: token 0xF3 (15+ literals) → "tpl\0", image_size 655 …
76 75 41 28 76 29 41 28 53 28 75 75 29 …   "vuA(v)A(S(uu))…" — classic descriptor
… 24 AE EA 42 2C 35 10 43 …                float32 LE: 117.34, 144.21 → an (x, y) in page points
```

The TPL `image_size` matches the LZ4 uncompressed size (655), which confirms the framing. Earlier attempts got meaningless output because they decompressed correctly but then read the result as protobuf instead of TPL.

### Practical notes

- Decode the protobuf without a schema and keep unknown fields. Field numbers drift between GN5 and GN6.
- Parse points strictly via the format string. Don't scan for anything that looks like a float.
- Treat descriptor variants as per-pen-tool and per-version, and dispatch on the format string itself.

## Sources

- parser-for-goodnotes wiki: https://github.com/Kaih1825/parser-for-goodnotes/wiki
- parser-for-goodnotes wiki, LZ4 and TPL chapter: https://github.com/Kaih1825/parser-for-goodnotes/wiki/03-compression-and-tpl-binary
- r/RELounge GoodNotes 5 reverse-engineering thread: https://www.reddit.com/r/RELounge/comments/jvutht/goodnotes_5_files_discussion/
