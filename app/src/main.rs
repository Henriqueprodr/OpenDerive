//! OpenDerive: handwritten notes with an offline maths tutor, graphs, search, linked pages,
//! practice exams, PDF/OneNote/Goodnotes import and LaTeX/PDF/PNG/SVG export.
//! Run with `--screenshot <file.png>` to draw ~120 frames, save a picture and quit.
//! `OPENDERIVE_WINDOW_SIZE=1440x900` sets the window size; in screenshot mode
//! `OPENDERIVE_SHOT_PAGE=<title>` opens that page and `OPENDERIVE_SHOT_VIEW` picks a view.

mod ai;
mod app;
mod cas;
mod claude_cli;
mod codex_cli;
mod close_guard;
mod export;
mod gestures;
mod goodnotes_ink;
mod graph;
mod icon;
mod import;
mod ink;
mod model;
mod panels;
mod practice;
mod recognize;
mod search;
mod segment;
mod settings_ui;
mod shell;
mod titlebar;
mod tutor;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot = None;
    let mut selftest = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                screenshot = Some(std::path::PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--selftest" => selftest = true,
            "--export-icon" if i + 1 < args.len() => {
                let size: u32 = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(1024);
                match icon::save_png(std::path::Path::new(&args[i + 1]), size) {
                    Ok(_) => println!("icon written"),
                    Err(e) => eprintln!("icon failed: {e}"),
                }
                return Ok(());
            }
            _ => {}
        }
        i += 1;
    }
    if selftest {
        selftest_run();
        return Ok(());
    }
    let size = model::env_var("WINDOW_SIZE")
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?])))
        .filter(|[w, h]| *w >= 900.0 && *h >= 600.0)
        .unwrap_or([1280.0, 860.0]);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size([900.0, 600.0]).with_title("OpenDerive").with_app_id("OpenDerive").with_icon(std::sync::Arc::new(icon::icon_data(256))).with_fullsize_content_view(true).with_title_shown(false).with_titlebar_shown(false),
        ..Default::default()
    };
    eframe::run_native("OpenDerive", options, Box::new(move |cc| {
        egui_extras_install(&cc.egui_ctx);
        let launch_args: Vec<String> = std::env::args().collect();
        let mut app = app::App::new(cc, screenshot.clone());
        if screenshot.is_none() {
            app.open_launch_args(&launch_args);
        }
        Ok(Box::new(app))
    }))
}

fn egui_extras_install(ctx: &eframe::egui::Context) {
    ctx.add_image_loader(std::sync::Arc::new(PngLoader::default()));
}

/// Minimal PNG/JPEG bytes loader for images stored in pages (bytes:// URIs).
#[derive(Default)]
struct PngLoader {
    cache: std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<eframe::egui::ColorImage>>>,
}

impl eframe::egui::load::ImageLoader for PngLoader {
    fn id(&self) -> &str {
        "openderive.png"
    }
    fn load(&self, ctx: &eframe::egui::Context, uri: &str, _hint: eframe::egui::SizeHint) -> eframe::egui::load::ImageLoadResult {
        use eframe::egui::load::{BytesPoll, ImageLoadResult, ImagePoll, LoadError};
        if let Some(img) = self.cache.lock().unwrap().get(uri) {
            return ImageLoadResult::Ok(ImagePoll::Ready { image: img.clone() });
        }
        match ctx.try_load_bytes(uri) {
            Ok(BytesPoll::Ready { bytes, .. }) => match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let ci = std::sync::Arc::new(eframe::egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()));
                    self.cache.lock().unwrap().insert(uri.to_string(), ci.clone());
                    ImageLoadResult::Ok(ImagePoll::Ready { image: ci })
                }
                Err(e) => ImageLoadResult::Err(LoadError::Loading(e.to_string())),
            },
            Ok(BytesPoll::Pending { size }) => ImageLoadResult::Ok(ImagePoll::Pending { size }),
            Err(e) => ImageLoadResult::Err(e),
        }
    }
    fn forget(&self, uri: &str) {
        self.cache.lock().unwrap().remove(uri);
    }
    fn forget_all(&self) {
        self.cache.lock().unwrap().clear();
    }
    fn byte_size(&self) -> usize {
        self.cache.lock().unwrap().values().map(|i| i.pixels.len() * 4).sum()
    }
}

/// Command-line checks of the maths engines (no window).
fn selftest_run() {
    let reader = recognize::Reader::new(&[]);
    for line in ["2(x+3)+2x=26", "4x+6=26", "4x=26+6", "x^2"] {
        let strokes = recognize::write_text(line, 100.0, 100.0, 44.0, 7);
        let (text, _, conf) = reader.read_line(&strokes);
        println!("write {line:<14} -> read {text:<14} ({:.0}%)", conf * 100.0);
    }
    let mut page = model::Page::new("t");
    page.elements = tutor::demo_working(118.0, 430.0);
    let (v, _) = tutor::analyse_page(&page, &reader, &Default::default());
    for x in &v {
        println!("line '{}' -> {:?} {} {:?} hint={:?}", x.text, x.correct, x.code, x.error_nature, x.hint);
    }
    let pts = [(0.0, 1.1), (1.0, 2.9), (2.0, 5.2), (3.0, 6.8), (4.0, 9.1)];
    if let Some(f) = graph::fit_auto(&pts) {
        println!("auto fit: {} R2={:.4} ({})", f.expression, f.r2, f.kind);
    }
    let docs = vec![
        search::Doc { page_id: 1, title: "Derivatives".into(), text: "derivative gradient slope power rule tangent".into() },
        search::Doc { page_id: 2, title: "Rectangle".into(), text: "rectangle perimeter equation solve x".into() },
    ];
    for h in search::search(&docs, "slope of a curve") {
        println!("search: {} {:.2}", h.title, h.score);
    }
    let req = practice::Request { topics: vec!["calculus".into(), "algebra".into()], counts: vec![("short-answer".into(), 2), ("multiple-choice".into(), 1)], total_marks: Some(10), include_solutions: true, custom_prompt: String::new(), seed: 42 };
    for p in practice::generate(&req) {
        println!("exam: [{}] {} -> {}", p.marks, p.question, p.answer);
    }
}

#[cfg(test)]
mod t {
    #[test]
    fn templates_self() {
        let r = crate::recognize::Reader::new(&[]);
        for t in crate::recognize::builtin_templates() {
            let s: Vec<Vec<(f32, f32)>> = t.strokes.iter().map(|s| s.iter().map(|p| (p.0 * 40.0, p.1 * 60.0)).collect()).collect();
            let (l, sc) = r.classify(&s);
            println!("{} -> {} {:.2}", t.label, l, sc);
        }
        for ch in ["4", "6", "3", "2"] {
            let s = crate::recognize::write_text(ch, 0.0, 0.0, 44.0, 3);
            let (l, sc) = r.classify(&s);
            println!("written {} ({} strokes, {} pts) -> {} {:.2}", ch, s.len(), s[0].len(), l, sc);
        }
    }
}
#[cfg(test)]
mod t2 {
    #[test]
    fn sup() {
        let r = crate::recognize::Reader::new(&[]);
        let s = crate::recognize::write_text("x^2", 100.0, 100.0, 44.0, 7);
        let (t, syms, _) = r.read_line(&s);
        println!("TEXT {t}");
        for y in syms { println!("SYM {} {:.1} {:.1} {:.1} {:.1}", y.label, y.x0, y.y0, y.x1, y.y1); }
    }
}
#[cfg(test)]
mod t5 {
    use crate::panels::{OpenFileState, import_kind};
    use std::path::{Path, PathBuf};
    #[test]
    fn open_file_handoff() {
        let mut s = OpenFileState::default();
        // not ready: newer replaces pending
        assert_eq!(s.deliver(PathBuf::from("a.pdf")), None);
        assert_eq!(s.deliver(PathBuf::from("b.pdf")), None);
        // first take marks ready and hands over the newest
        assert_eq!(s.take_pending(), Some(PathBuf::from("b.pdf")));
        assert_eq!(s.take_pending(), None);
        assert_eq!(s.deliver(PathBuf::from("c.pdf")), Some(PathBuf::from("c.pdf")));
        assert_eq!(import_kind(Path::new("X.PDF")), Some("pdf"));
        assert_eq!(import_kind(Path::new("n.goodnotes")), Some("goodnotes"));
        assert_eq!(import_kind(Path::new("evil.exe")), None);
    }
}

#[cfg(test)]
mod t4 {
    #[test]
    fn launch_args_follow_first_pdf_rule() {
        let dir = std::env::temp_dir().join("openderive-launch-test");
        let _ = std::fs::create_dir_all(&dir);
        let a = dir.join("A.PDF");
        let b = dir.join("b.pdf");
        let c = dir.join("notes.one");
        let d = dir.join("readme.txt");
        for p in [&a, &b, &c, &d] {
            std::fs::write(p, b"x").unwrap();
        }
        let s = |p: &std::path::Path| p.display().to_string();
        let args = vec!["openderive".to_string(), s(&a), s(&b), s(&c), s(&d)];
        let got = crate::panels::launch_import_paths(&args);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, "pdf");
        assert_eq!(got[0].1, a);
        assert_eq!(got[1].0, "one");
        assert!(crate::panels::launch_import_paths(&["openderive".to_string()]).is_empty());
    }
}
#[cfg(test)]
mod t3 {
    #[test]
    fn export_sessions_rules() {
        use crate::export::*;
        let dir = std::env::temp_dir().join(format!("openderive_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("out.txt");
        let mut s = ExportSessions::new();
        let id = s.begin("main", &target, 10).unwrap();
        assert!(s.append(&id, 5, b"x").is_err(), "out of order rejected");
        s.append(&id, 0, b"hello").unwrap();
        assert!(s.finish(&id).is_err(), "size mismatch rejected");
        assert!(!target.exists());
        let id = s.begin("main", &target, 5).unwrap();
        s.append(&id, 0, b"hello").unwrap();
        s.finish(&id).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"hello");
        assert!(s.begin("main", &target, EXPORT_TOTAL_MAX + 1).is_err());
        let ids: Vec<_> = (0..4).map(|i| s.begin("w", &dir.join(format!("f{i}")), 1).unwrap()).collect();
        assert!(s.begin("w", &dir.join("f5"), 1).is_err(), "max 4 per owner");
        for i in ids { s.abort(&i); }
        // gated read
        assert!(crate::import::read_gated_bytes(&target, &["pdf"], 100).is_err(), "extension gate");
        let p = dir.join("a.pdf");
        std::fs::write(&p, vec![0u8; 200]).unwrap();
        assert!(crate::import::read_gated_bytes(&p, &["pdf"], 100).is_err(), "size cap");
        assert_eq!(crate::import::read_gated_bytes(&p, &["pdf"], 300).unwrap().len(), 200);
        assert_eq!(crate::import::import_cap_bytes(std::path::Path::new("x.ONE")), 268435456);
        let _ = std::fs::remove_dir_all(&dir);
        println!("EXPORT/IMPORT RULES OK");
    }
}
