# Corrections to the site entry (`~/projects/open_source/src/data/apps.ts`, slug `openderive`)

| Field | Site says | Code says |
|---|---|---|
| underTheHood | SwiftUI DocumentGroup app; CAS in an XPC helper; embedded Python runtime; Core Text/PDFKit export; File Coordination | Rust + egui/eframe single binary; in-process CAS (`cas.rs`); Python/JS code blocks run the user's own `python3`/`node`; export written by hand (`export.rs`); one JSON library file |
| minMacOS | macOS 14+ | macOS 11+ (`LSMinimumSystemVersion` 11.0) |
| arch | Apple Silicon | Universal (release builds with `bundle.sh --universal`) |
| capabilities: "Python cells" | "Put a Python cell next to a derivation" | Code blocks exist (Python, JavaScript, maths). Worth keeping, but it isn't the headline |
| capabilities: "Stays on your Mac / nothing uploaded" | absolute | True offline by default; with an AI connection on, line images go to Claude/ChatGPT/Anthropic |
| capabilities: physics "with units" | claimed | Not implemented as unit-aware algebra; drop it |
| description | typed derivations ("notebook") | **handwritten** maths with pen/trackpad ink; also graphs, search, practice exams, PDF/OneNote/Goodnotes import |
| fallback | "In development" | 0.1.0 release notes in `.portfolio/app.json` |
| icon | — | Graduate icon: `app/assets/icon.png` (1024) / `app/assets/icon/OpenDerive.svg` |
