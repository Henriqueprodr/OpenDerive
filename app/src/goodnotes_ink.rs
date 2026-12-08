//! Goodnotes handwriting: turns the stroke records inside a `.goodnotes` file into ink.
//! Follows the field mapping in docs/goodnotes-ink-format.md (community reverse engineering of
//! the Goodnotes file format, not an official spec):
//!   notes/*        varint-length-prefixed protobuf records, no schema
//!   stroke field   Apple LZ4 stream ("bv41" | u32 raw | u32 stored | raw LZ4 block, "bv4-"
//!                  stored blocks, "bv4$" end) followed by a protobuf trailer
//!   payload        TPL image: "tpl", flags, u32 size, format string, packed values
//!   trailer        field 4 = colour (fixed32 floats R, G, B, A; A < ~0.95 ⇒ highlighter),
//!                  field 6 = lasso translation (dx, dy) added to every point
//! Points are float32 bits stored in `u` fields.

#[derive(Clone, Debug, PartialEq)]
pub struct InkStroke {
    pub pts: Vec<(f32, f32)>,
    pub color: [u8; 4],
    pub highlighter: bool,
}

// ------------------------------------------------------------------ protobuf (schemaless)

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    let mut shift = 0;
    loop {
        let byte = *b.get(*i)?;
        *i += 1;
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

/// (field number, wire type, bytes for LEN / fixed, value for varint)
fn fields(b: &[u8]) -> Option<Vec<(u64, u8, Vec<u8>, u64)>> {
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        let (num, wt) = (key >> 3, (key & 7) as u8);
        if num == 0 {
            return None;
        }
        match wt {
            0 => {
                let v = varint(b, &mut i)?;
                out.push((num, 0, vec![], v));
            }
            1 => {
                let s = b.get(i..i + 8)?.to_vec();
                i += 8;
                out.push((num, 1, s, 0));
            }
            2 => {
                let len = varint(b, &mut i)? as usize;
                let s = b.get(i..i.checked_add(len)?)?.to_vec();
                i += len;
                out.push((num, 2, s, 0));
            }
            5 => {
                let s = b.get(i..i + 4)?.to_vec();
                i += 4;
                out.push((num, 5, s, 0));
            }
            _ => return None,
        }
    }
    Some(out)
}

fn f32_at(b: &[u8]) -> f32 {
    f32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Colour (field 4) and lasso translation (field 6) from the trailer after "bv4$".
fn trailer(b: &[u8]) -> ([f32; 4], (f32, f32)) {
    let mut rgba = [0.0, 0.0, 0.0, 1.0];
    let mut shift = (0.0, 0.0);
    if let Some(fs) = fields(b) {
        for (num, wt, bytes, _) in fs {
            if wt != 2 {
                continue;
            }
            let Some(inner) = fields(&bytes) else { continue };
            for (n, w, v, _) in inner {
                if w != 5 {
                    continue;
                }
                let f = f32_at(&v);
                match (num, n) {
                    (4, 1..=4) => rgba[(n - 1) as usize] = f,
                    (6, 1) => shift.0 = f,
                    (6, 2) => shift.1 = f,
                    _ => {}
                }
            }
        }
    }
    (rgba, shift)
}

// ------------------------------------------------------------------ Apple LZ4

/// One raw LZ4 block (no frame), appended to `out`; matches may reach back into earlier blocks.
pub fn lz4_block(src: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let mut i = 0;
    while i < src.len() {
        let tok = src[i];
        i += 1;
        let mut lit = (tok >> 4) as usize;
        if lit == 15 {
            loop {
                let b = *src.get(i)?;
                i += 1;
                lit += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        out.extend_from_slice(src.get(i..i.checked_add(lit)?)?);
        i += lit;
        if i >= src.len() {
            break; // the last sequence is literals only
        }
        let off = u16::from_le_bytes([*src.get(i)?, *src.get(i + 1)?]) as usize;
        i += 2;
        if off == 0 || off > out.len() || off > 65536 {
            return None;
        }
        let mut ml = (tok & 15) as usize;
        if ml == 15 {
            loop {
                let b = *src.get(i)?;
                i += 1;
                ml += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        ml += 4;
        let p = out.len() - off;
        for k in 0..ml {
            let b = out[p + k];
            out.push(b);
        }
        if out.len() > 64 << 20 {
            return None;
        }
    }
    Some(())
}

fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

/// Decompress a "bv41…bv4$" stream; returns the payload and the trailer bytes after it.
pub fn apple_lz4(b: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let mut out = vec![];
    let mut i = 0;
    loop {
        let magic = b.get(i..i + 4)?;
        match magic {
            b"bv41" => {
                let raw = u32_at(b, i + 4)?;
                let stored = u32_at(b, i + 8)?;
                let start = out.len();
                lz4_block(b.get(i + 12..i + 12 + stored)?, &mut out)?;
                if out.len() - start != raw {
                    return None;
                }
                i += 12 + stored;
            }
            b"bv4-" => {
                let n = u32_at(b, i + 4)?;
                // the note lists the size twice; Apple's own framing has it once
                let skip = if u32_at(b, i + 8) == Some(n) { 12 } else { 8 };
                out.extend_from_slice(b.get(i + skip..i + skip + n)?);
                i += skip + n;
            }
            b"bv4$" => return Some((out, &b[i + 4..])),
            _ => return None,
        }
    }
}

// ------------------------------------------------------------------ TPL

#[derive(Clone, Debug)]
enum Fmt {
    Scalar(u8),
    Arr(Vec<Fmt>),
    Tup(Vec<Fmt>),
}

#[derive(Clone, Debug)]
pub enum Val {
    Num(f64),
    Bits(u32),
    Str(String),
    List(Vec<Val>),
}

impl Val {
    fn as_f32(&self) -> Option<f32> {
        match self {
            Val::Bits(b) => Some(f32::from_bits(*b)),
            Val::Num(n) => Some(*n as f32),
            _ => None,
        }
    }
    fn as_int(&self) -> Option<i64> {
        match self {
            Val::Num(n) => Some(*n as i64),
            Val::Bits(b) => Some(*b as i64),
            _ => None,
        }
    }
}

fn parse_fmt(s: &[u8], i: &mut usize) -> Option<Vec<Fmt>> {
    let mut out = vec![];
    while *i < s.len() {
        let c = s[*i];
        *i += 1;
        match c {
            b'A' | b'S' => {
                if s.get(*i) != Some(&b'(') {
                    return None;
                }
                *i += 1;
                let inner = parse_fmt(s, i)?;
                out.push(if c == b'A' { Fmt::Arr(inner) } else { Fmt::Tup(inner) });
            }
            b')' => return Some(out),
            b'c' | b'j' | b'v' | b'i' | b'u' | b'I' | b'U' | b'f' | b's' | b'B' => out.push(Fmt::Scalar(c)),
            _ => return None,
        }
    }
    Some(out)
}

fn read_vals(fmt: &[Fmt], b: &[u8], i: &mut usize, budget: &mut usize) -> Option<Vec<Val>> {
    let mut out = vec![];
    for f in fmt {
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        out.push(match f {
            Fmt::Scalar(c) => {
                let (n, v) = match c {
                    b'c' => (1, Val::Num(*b.get(*i)? as i8 as f64)),
                    b'B' => (1, Val::Num(*b.get(*i)? as f64)),
                    b'j' => (2, Val::Num(i16::from_le_bytes(b.get(*i..*i + 2)?.try_into().ok()?) as f64)),
                    b'v' => (2, Val::Num(u16::from_le_bytes(b.get(*i..*i + 2)?.try_into().ok()?) as f64)),
                    b'i' => (4, Val::Num(i32::from_le_bytes(b.get(*i..*i + 4)?.try_into().ok()?) as f64)),
                    b'u' => (4, Val::Bits(u32::from_le_bytes(b.get(*i..*i + 4)?.try_into().ok()?))),
                    b'I' => (8, Val::Num(i64::from_le_bytes(b.get(*i..*i + 8)?.try_into().ok()?) as f64)),
                    b'U' => (8, Val::Num(u64::from_le_bytes(b.get(*i..*i + 8)?.try_into().ok()?) as f64)),
                    b'f' => (8, Val::Num(f64::from_le_bytes(b.get(*i..*i + 8)?.try_into().ok()?))),
                    b's' => {
                        let len = u32_at(b, *i)?;
                        let s = String::from_utf8_lossy(b.get(*i + 4..*i + 4 + len)?).to_string();
                        (4 + len, Val::Str(s))
                    }
                    _ => return None,
                };
                *i += n;
                v
            }
            Fmt::Tup(inner) => Val::List(read_vals(inner, b, i, budget)?),
            Fmt::Arr(inner) => {
                let count = u32_at(b, *i)?;
                *i += 4;
                if count > 2_000_000 {
                    return None;
                }
                let mut items = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let v = read_vals(inner, b, i, budget)?;
                    items.push(if v.len() == 1 { v.into_iter().next().unwrap() } else { Val::List(v) });
                }
                Val::List(items)
            }
        });
    }
    Some(out)
}

/// The TPL format string and its values.
pub fn tpl(b: &[u8]) -> Option<(String, Vec<Val>)> {
    if !b.starts_with(b"tpl") {
        return None;
    }
    if b.get(3)? & 1 == 1 {
        return None; // big-endian images aren't used by Goodnotes
    }
    let nul = b[8..].iter().position(|&c| c == 0)? + 8;
    let fmt_s = std::str::from_utf8(&b[8..nul]).ok()?.to_string();
    let fmt = parse_fmt(fmt_s.as_bytes(), &mut 0)?;
    let mut i = nul + 1;
    let mut budget = 4_000_000;
    let vals = read_vals(&fmt, b, &mut i, &mut budget)?;
    Some((fmt_s, vals))
}

fn tuples(v: &Val) -> Vec<Vec<f32>> {
    match v {
        Val::List(items) => items.iter().filter_map(|t| match t {
            Val::List(xs) => xs.iter().map(|x| x.as_f32()).collect::<Option<Vec<f32>>>(),
            _ => None,
        }).collect(),
        _ => vec![],
    }
}

/// Polylines from a decoded TPL image, dispatching on the format string.
pub fn strokes_from_tpl(fmt: &str, vals: &[Val]) -> Vec<Vec<(f32, f32)>> {
    let finite = |p: &(f32, f32)| p.0.is_finite() && p.1.is_finite() && p.0.abs() < 1e6 && p.1.abs() < 1e6;
    if fmt.starts_with("vuA(v)A(S(uu))A(S(uuuu))") && vals.len() >= 5 {
        // classic: pen-state array (0 = pen-up break), start points, quadratic segments
        let states: Vec<i64> = match &vals[2] {
            Val::List(xs) => xs.iter().filter_map(|x| x.as_int()).collect(),
            _ => vec![],
        };
        let starts = tuples(&vals[3]);
        let segs = tuples(&vals[4]);
        let mut out = vec![];
        let mut si = 0;
        let mut cur: Vec<(f32, f32)> = starts.first().map(|s| vec![(s[0], s[1])]).unwrap_or_default();
        for (k, s) in segs.iter().enumerate() {
            if s.len() < 4 {
                continue;
            }
            if k > 0 && states.get(k) == Some(&0) && si + 1 < starts.len() {
                if cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                }
                si += 1;
                cur = vec![(starts[si][0], starts[si][1])];
            }
            let p0 = *cur.last().unwrap_or(&(s[0], s[1]));
            for step in 1..=4 {
                let t = step as f32 / 4.0;
                let u = 1.0 - t;
                cur.push((u * u * p0.0 + 2.0 * u * t * s[0] + t * t * s[2], u * u * p0.1 + 2.0 * u * t * s[1] + t * t * s[3]));
            }
        }
        if cur.len() > 1 {
            out.push(cur);
        }
        return out.into_iter().map(|s| s.into_iter().filter(finite).collect::<Vec<_>>()).filter(|s| s.len() > 1).collect();
    }
    // other descriptors: the first array of point tuples (x, y, …); 6-tuples carry two points
    for v in vals {
        let ts = tuples(v);
        if ts.len() >= 2 && ts.iter().all(|t| t.len() >= 2) {
            let w = ts[0].len();
            let mut pts = vec![];
            for t in &ts {
                pts.push((t[0], t[1]));
                if w == 6 {
                    pts.push((t[2], t[3]));
                }
            }
            let pts: Vec<_> = pts.into_iter().filter(finite).collect();
            if pts.len() > 1 {
                return vec![pts];
            }
        }
    }
    vec![]
}

/// Every LEN field (searched a few levels deep) that holds an Apple LZ4 stream.
fn find_streams<'a>(b: &'a [u8], depth: usize, out: &mut Vec<Vec<u8>>) {
    if b.starts_with(b"bv41") || b.starts_with(b"bv4-") {
        out.push(b.to_vec());
        return;
    }
    if depth == 0 {
        return;
    }
    if let Some(fs) = fields(b) {
        for (_, wt, bytes, _) in fs {
            if wt == 2 && bytes.len() >= 12 {
                find_streams(&bytes, depth - 1, out);
            }
        }
    }
}

/// All strokes in one `notes/` file (a run of varint-framed records).
pub fn decode_notes_file(b: &[u8]) -> (Vec<InkStroke>, usize) {
    let mut strokes = vec![];
    let mut unreadable = 0;
    let mut i = 0;
    let mut streams = vec![];
    while i < b.len() {
        let start = i;
        let Some(len) = varint(b, &mut i) else { break };
        let Some(rec) = b.get(i..i.saturating_add(len as usize)) else { break };
        i += len as usize;
        if i <= start {
            break;
        }
        find_streams(rec, 4, &mut streams);
    }
    for s in streams {
        // one unreadable stroke doesn't stop the rest
        let Some((payload, tail)) = apple_lz4(&s) else {
            unreadable += 1;
            continue;
        };
        let Some((fmt, vals)) = tpl(&payload) else {
            unreadable += 1;
            continue;
        };
        let (rgba, (dx, dy)) = trailer(tail);
        let to8 = |f: f32| (f.clamp(0.0, 1.0) * 255.0).round() as u8;
        for pts in strokes_from_tpl(&fmt, &vals) {
            strokes.push(InkStroke {
                pts: pts.into_iter().map(|(x, y)| (x + dx, y + dy)).collect(),
                color: [to8(rgba[0]), to8(rgba[1]), to8(rgba[2]), 255],
                highlighter: rgba[3] < 0.95,
            });
        }
    }
    (strokes, unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A literal-only LZ4 block (valid raw LZ4) holding `data`.
    fn lz4_literals(data: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        let n = data.len();
        if n >= 15 {
            out.push(0xF0);
            let mut rest = n - 15;
            while rest >= 255 {
                out.push(255);
                rest -= 255;
            }
            out.push(rest as u8);
        } else {
            out.push((n as u8) << 4);
        }
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn decodes_classic_stroke_with_colour_and_shift() {
        // TPL image: vuA(v)A(S(uu))A(S(uuuu))vA(f)
        let fmt = b"vuA(v)A(S(uu))A(S(uuuu))vA(f)\0";
        let mut body = vec![];
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&1u32.to_le_bytes());
        for f in [117.34f32, 144.21] {
            body.extend_from_slice(&f.to_bits().to_le_bytes());
        }
        body.extend_from_slice(&2u32.to_le_bytes());
        for f in [120.0f32, 150.0, 130.0, 150.0, 140.0, 150.0, 150.0, 140.0] {
            body.extend_from_slice(&f.to_bits().to_le_bytes());
        }
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        let mut img = b"tpl\0".to_vec();
        let size = 8 + fmt.len() + body.len();
        img.extend_from_slice(&(size as u32).to_le_bytes());
        img.extend_from_slice(fmt);
        img.extend_from_slice(&body);
        let block = lz4_literals(&img);
        let mut stream = b"bv41".to_vec();
        stream.extend_from_slice(&(img.len() as u32).to_le_bytes());
        stream.extend_from_slice(&(block.len() as u32).to_le_bytes());
        stream.extend_from_slice(&block);
        stream.extend_from_slice(b"bv4$");
        // trailer: field 4 colour (red, alpha 1), field 6 shift (+10, +5)
        let colour: Vec<u8> = [(1u8, 1.0f32), (2, 0.0), (3, 0.0), (4, 1.0)].iter().flat_map(|(n, f)| {
            let mut v = vec![(n << 3) | 5];
            v.extend_from_slice(&f.to_le_bytes());
            v
        }).collect();
        stream.extend_from_slice(&[(4 << 3) | 2, colour.len() as u8]);
        stream.extend_from_slice(&colour);
        let shift: Vec<u8> = [(1u8, 10.0f32), (2, 5.0)].iter().flat_map(|(n, f)| {
            let mut v = vec![(n << 3) | 5];
            v.extend_from_slice(&f.to_le_bytes());
            v
        }).collect();
        stream.extend_from_slice(&[(6 << 3) | 2, shift.len() as u8]);
        stream.extend_from_slice(&shift);
        // record: field 3 = stroke bytes, framed by a varint length
        let mut rec = vec![(3 << 3) | 2];
        let mut l = stream.len();
        while l >= 0x80 {
            rec.push((l as u8 & 0x7f) | 0x80);
            l >>= 7;
        }
        rec.push(l as u8);
        rec.extend_from_slice(&stream);
        let mut file = vec![];
        let mut l = rec.len();
        while l >= 0x80 {
            file.push((l as u8 & 0x7f) | 0x80);
            l >>= 7;
        }
        file.push(l as u8);
        file.extend_from_slice(&rec);
        let (strokes, bad) = decode_notes_file(&file);
        assert_eq!(bad, 0);
        assert_eq!(strokes.len(), 1);
        let s = &strokes[0];
        assert_eq!(s.color, [255, 0, 0, 255]);
        assert!(!s.highlighter);
        assert!((s.pts[0].0 - 127.34).abs() < 0.01 && (s.pts[0].1 - 149.21).abs() < 0.01);
        let last = s.pts.last().unwrap();
        assert!((last.0 - 160.0).abs() < 0.01 && (last.1 - 145.0).abs() < 0.01);
    }

    #[test]
    fn lz4_match_copies_history() {
        // "abcabcabc": 3 literals then a match of 6 at offset 3
        let src = [0x32, b'a', b'b', b'c', 3, 0, 0x00 | 0x10, b'!'];
        let mut src = src.to_vec();
        src[0] = (3 << 4) | 2; // 3 literals, match length 2+4
        src[6] = 0x10; // final sequence: 1 literal
        let mut out = vec![];
        lz4_block(&src, &mut out).unwrap();
        assert_eq!(out, b"abcabcabc!");
    }
}
