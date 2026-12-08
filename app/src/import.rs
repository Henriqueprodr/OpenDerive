//! Importing: PDF (write straight onto any PDF), OneNote sections (.one) and Goodnotes
//! documents (.goodnotes). Limits: 200 PDF pages, 50 MiB per PDF, 256 MiB per OneNote file,
//! 100 MiB for anything else.

use crate::model::*;
use base64::Engine;
use std::io::Read;

pub const MAX_PDF_IMPORT_PAGES: usize = 200;
pub const MAX_PDF_IMPORT_BYTES: usize = 52428800; // 50 MiB
pub const MAX_ONENOTE_IMPORT_BYTES: usize = 268435456; // 256 MiB (one/onepkg)
pub const MAX_IMPORT_BYTES: usize = 104857600; // 100 MiB

/// Extensions accepted for opened/imported files (some have no reader yet and are refused later).
pub const IMPORT_EXTENSIONS: [&str; 10] = ["one", "onepkg", "goodnotes", "docx", "freenotes", "freenotesv2", "freebackup", "derive", "zip", "pdf"];

/// Size cap by extension (lower-cased): "one"/"onepkg" get 256 MiB, PDFs 50 MiB, everything
/// else 100 MiB.
pub fn import_cap_bytes(path: &std::path::Path) -> usize {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("one") | Some("onepkg") => MAX_ONENOTE_IMPORT_BYTES,
        Some("pdf") => MAX_PDF_IMPORT_BYTES,
        _ => MAX_IMPORT_BYTES,
    }
}

fn ext_allowed(path: &std::path::Path, allowed: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).map(|e| allowed.iter().any(|a| a.eq_ignore_ascii_case(e))).unwrap_or(false)
}

/// Reads an imported file safely: extension allowed (checked on the given and the canonical
/// path), must be a regular file (symlink_metadata), the opened handle must be the same file
/// (device + inode match), size ≤ cap, and the read is bounded to cap + 1 bytes.
pub fn read_gated_bytes(path: &std::path::Path, allowed: &[&str], cap: usize) -> Result<Vec<u8>, String> {
    if !ext_allowed(path, allowed) {
        return Err("This kind of file can't be imported.".into());
    }
    let canon = std::fs::canonicalize(path).map_err(|e| format!("Couldn't open that file: {e}"))?;
    if !ext_allowed(&canon, allowed) {
        return Err("This kind of file can't be imported.".into());
    }
    let meta = std::fs::symlink_metadata(&canon).map_err(|e| format!("Couldn't open that file: {e}"))?;
    if !meta.file_type().is_file() {
        return Err("That isn't a regular file.".into());
    }
    let f = std::fs::File::open(&canon).map_err(|e| format!("Couldn't open that file: {e}"))?;
    let fm = f.metadata().map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if fm.dev() != meta.dev() || fm.ino() != meta.ino() {
            return Err("The file changed while it was being opened.".into());
        }
    }
    if !fm.is_file() {
        return Err("That isn't a regular file.".into());
    }
    if fm.len() as usize > cap {
        return Err(format!("This file is larger than {} MB.", cap / 1_048_576));
    }
    let mut buf = Vec::new();
    f.take(cap as u64 + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() > cap {
        return Err(format!("This file is larger than {} MB.", cap / 1_048_576));
    }
    Ok(buf)
}

pub struct Imported {
    pub section_title: String,
    pub pages: Vec<Page>,
    pub note: String,
}

fn image_element(png: &[u8], x: f32, y: f32, max_w: f32, pdf_page: bool) -> Option<Element> {
    let img = image::load_from_memory(png).ok()?;
    let (pw, ph) = (img.width(), img.height());
    let scale = (max_w / pw as f32).min(1.0e6);
    let mut out = vec![];
    // re-encode as PNG so every image is stored the same way
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
    Some(Element::new(
        x,
        y,
        ElementKind::Image { png_b64: base64::engine::general_purpose::STANDARD.encode(&out), w: pw as f32 * scale, h: ph as f32 * scale, px_w: pw, px_h: ph, pdf_page },
    ))
}

/// Render each PDF page to an image that becomes the page's background; the user writes on top.
pub fn pdf_pages(bytes: Vec<u8>, title: &str) -> Result<Vec<Page>, String> {
    if bytes.len() > MAX_PDF_IMPORT_BYTES {
        return Err("This PDF is larger than 50 MB.".into());
    }
    let pdf = hayro::hayro_syntax::Pdf::new(bytes).map_err(|e| format!("Couldn't read this PDF: {e:?}"))?;
    let cache = hayro::RenderCache::new();
    let interp = hayro::hayro_interpret::InterpreterSettings::default();
    let rs = hayro::RenderSettings::default();
    let mut pages = vec![];
    for (i, p) in pdf.pages().iter().enumerate().take(MAX_PDF_IMPORT_PAGES) {
        let (w, _h) = p.render_dimensions();
        let scale = (PAGE_WIDTH * 1.5 / w.max(1.0)).min(4.0);
        let pix = hayro::render(p, &cache, &interp, &rs, &hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE });
        let png = pix.into_png().map_err(|e| format!("{e:?}"))?;
        let mut page = Page::new(&format!("{title} — page {}", i + 1));
        page.auto_title = false;
        page.paper = Paper::Blank;
        if let Some(mut el) = image_element(&png, 0.0, 0.0, PAGE_WIDTH, true) {
            el.created = 0.0;
            page.elements.push(el);
        }
        pages.push(page);
    }
    if pages.is_empty() {
        return Err("This PDF has no pages.".into());
    }
    Ok(pages)
}

const INK_UNIT_PX: f32 = 0.0378; // 0.01 mm at 96 dpi (onenote_parser docs)
const HALF_INCH_PX: f32 = 48.0;

fn collect_ink(ink: &onenote_parser::contents::Ink, ox: f32, oy: f32, out: &mut Vec<Element>) {
    let ox = ox + ink.offset_horizontal().unwrap_or(0.0) * HALF_INCH_PX;
    let oy = oy + ink.offset_vertical().unwrap_or(0.0) * HALF_INCH_PX;
    for s in ink.ink_strokes() {
        let pts: Vec<Pt> = s.absolute_path().iter().map(|p| Pt { x: ox + p.x() * INK_UNIT_PX, y: oy + p.y() * INK_UNIT_PX, p: 0.5, t: 0.0 }).collect();
        if pts.len() < 2 {
            continue;
        }
        let c = s.color().unwrap_or(0);
        let color = [(c & 0xff) as u8, ((c >> 8) & 0xff) as u8, ((c >> 16) & 0xff) as u8, 255];
        let w = (s.width() * INK_UNIT_PX).clamp(1.0, 12.0);
        let mut e = Element::new(0.0, 0.0, ElementKind::Stroke { pts, style: PenStyle::Pen, color, width: w });
        e.created = 0.0;
        out.push(e);
    }
    for g in ink.child_groups() {
        collect_ink(g, ox, oy, out);
    }
}

fn outline_text(items: &[onenote_parser::contents::OutlineItem], out: &mut String, ink: &mut Vec<Element>, ox: f32, oy: f32) {
    for it in items {
        if let Some(el) = it.element() {
            for c in el.contents() {
                if let Some(rt) = c.rich_text() {
                    out.push_str(rt.text());
                    out.push('\n');
                }
                if let Some(i) = c.ink() {
                    collect_ink(i, ox, oy, ink);
                }
            }
            outline_text(el.children(), out, ink, ox, oy);
        }
    }
}

pub fn onenote_section(bytes: &[u8], file_name: &str) -> Result<Imported, String> {
    if bytes.len() > MAX_ONENOTE_IMPORT_BYTES {
        return Err("This OneNote file is larger than 256 MB.".into());
    }
    let parser = onenote_parser::Parser::new();
    let section = parser
        .parse_section_buffer(bytes, typed_path::TypedPath::derive(file_name))
        .map_err(|e| format!("Couldn't read this OneNote section: {e}"))?;
    let mut pages = vec![];
    for series in section.page_series() {
        for p in series.pages() {
            let title = p.title_text().unwrap_or("Untitled page").to_string();
            let mut page = Page::new(&title);
            page.auto_title = false;
            let mut y = 120.0;
            for c in p.contents() {
                if let Some(o) = c.outline() {
                    let ox = o.offset_horizontal().unwrap_or(0.0) * HALF_INCH_PX + 60.0;
                    let oy = o.offset_vertical().unwrap_or(0.0) * HALF_INCH_PX;
                    let mut text = String::new();
                    let mut ink = vec![];
                    outline_text(o.items(), &mut text, &mut ink, ox, oy);
                    if !text.trim().is_empty() {
                        let ty = if oy > 0.0 { oy } else { y };
                        page.elements.push(Element::new(ox.max(RULED_MARGIN_X + 12.0), ty, ElementKind::Text { text: text.trim_end().into(), size: 22.0, color: [25, 25, 25, 255], width: 820.0 }));
                        y = ty + 30.0 * (text.lines().count() as f32 + 1.0);
                    }
                    page.elements.extend(ink);
                } else if let Some(i) = c.ink() {
                    let mut ink = vec![];
                    collect_ink(i, 0.0, 0.0, &mut ink);
                    page.elements.extend(ink);
                } else if let Some(img) = c.image() {
                    if let Some(mut r) = img.read() {
                        let mut buf = vec![];
                        if r.read_to_end(&mut buf).is_ok() {
                            if let Some(e) = image_element(&buf, RULED_MARGIN_X + 12.0, y, 640.0, false) {
                                y += e.bounds().h + 20.0;
                                page.elements.push(e);
                            }
                        }
                    }
                }
            }
            pages.push(page);
        }
    }
    Ok(Imported { section_title: section.display_name().to_string(), pages, note: String::new() })
}

/// Goodnotes: a zip with index.notes.pb, notes/<id> (protobuf ink records, partly LZ4) and
/// attachments/ (background PDFs and images). OpenDerive imports the attachments (PDF
/// backgrounds and pictures) page by page; the protobuf ink layer is not decoded yet.
pub fn goodnotes(bytes: &[u8], title: &str) -> Result<Imported, String> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("This file is larger than 100 MB.".into());
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| "This isn't a Goodnotes document (not a zip).".to_string())?;
    let mut names: Vec<String> = (0..zip.len()).filter_map(|i| zip.by_index(i).ok().map(|f| f.name().to_string())).collect();
    names.sort();
    if names.iter().any(|n| n.ends_with(".encrypted") || n.contains("encryption")) {
        return Err("Password-protected GoodNotes files are not supported.".into());
    }
    let mut pages = vec![];
    for n in names.iter().filter(|n| n.starts_with("attachments/")) {
        let mut buf = vec![];
        {
            let mut f = zip.by_name(n).map_err(|e| e.to_string())?;
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        }
        if buf.starts_with(b"%PDF") {
            if let Ok(mut ps) = pdf_pages(buf, title) {
                pages.append(&mut ps);
            }
        } else if let Some(e) = image_element(&buf, 0.0, 0.0, PAGE_WIDTH, true) {
            let mut p = Page::new(&format!("{title} — page {}", pages.len() + 1));
            p.paper = Paper::Blank;
            p.elements.push(e);
            pages.push(p);
        }
    }
    // handwriting: one notes/ file per page, decoded with the bv41 → TPL → trailer mapping
    let note_files: Vec<String> = names.iter().filter(|n| n.starts_with("notes/") && n.len() > 6 && !n.ends_with('/')).cloned().collect();
    let mut ink_pages: Vec<Vec<crate::goodnotes_ink::InkStroke>> = vec![];
    let mut unreadable = 0;
    for n in &note_files {
        let mut buf = vec![];
        {
            let mut f = zip.by_name(n).map_err(|e| e.to_string())?;
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        }
        let (strokes, bad) = crate::goodnotes_ink::decode_notes_file(&buf);
        unreadable += bad;
        if !strokes.is_empty() {
            ink_pages.push(strokes);
        }
    }
    let total_strokes: usize = ink_pages.iter().map(|p| p.len()).sum();
    let overlay = !pages.is_empty() && pages.len() == ink_pages.len();
    for (k, strokes) in ink_pages.into_iter().enumerate() {
        // Goodnotes points are page points; fit the page width (US Letter, 612 pt, unless wider)
        let max_x = strokes.iter().flat_map(|s| s.pts.iter().map(|p| p.0)).fold(0.0f32, f32::max);
        let scale = PAGE_WIDTH / max_x.mul_add(1.05, 0.0).max(612.0);
        let els: Vec<Element> = strokes
            .into_iter()
            .map(|s| {
                let t = now_ms();
                let pts = s.pts.iter().enumerate().map(|(i, p)| Pt { x: p.0 * scale, y: p.1 * scale, p: 0.5, t: t + i as f64 }).collect();
                let style = if s.highlighter { PenStyle::Highlighter } else { PenStyle::Pen };
                Element::new(0.0, 0.0, ElementKind::Stroke { pts, style, color: s.color, width: if s.highlighter { 14.0 } else { 2.7 } })
            })
            .collect();
        if overlay {
            pages[k].elements.extend(els);
        } else {
            let mut p = Page::new(&format!("{title} — handwriting {}", k + 1));
            p.elements.extend(els);
            pages.push(p);
        }
    }
    if pages.is_empty() {
        let mut p = Page::new(title);
        p.elements.push(Element::new(RULED_MARGIN_X + 12.0, 80.0, ElementKind::Text { text: format!("Imported from Goodnotes, but none of its {} handwriting record(s) could be read.", note_files.len()), size: 22.0, color: [90, 90, 90, 255], width: 820.0 }));
        pages.push(p);
    }
    let note = if unreadable > 0 { format!("{total_strokes} stroke(s) imported; {unreadable} unreadable stroke(s) skipped") } else { format!("{total_strokes} stroke(s) imported") };
    Ok(Imported { section_title: title.into(), pages, note })
}
