<p align="center">
  <img src="docs/media/icon.png" width="96" height="96" alt="OpenDerive icon">
</p>

<h1 align="center">OpenDerive</h1>
<p align="center">Handwritten maths notes for macOS, with a tutor that checks each line of working.</p>
<p align="center">
  <a href="https://github.com/Henriqueprodr/OpenDerive/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/Henriqueprodr/OpenDerive"></a>
  <img alt="macOS" src="https://img.shields.io/badge/macOS-11%2B-black">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue">
</p>

<!-- <p align="center"><img src="docs/media/demo.gif" alt="OpenDerive demo" width="800"></p> -->

You write maths with a pen or trackpad. OpenDerive groups the ink into lines of working, reads each line, and checks it against the one before. A wrong step gets a red underline and a hint instead of the answer. Everything works offline. If you want better handwriting reading and written explanations, you can connect the Claude or ChatGPT plan you already have.

> **Unofficial rebuild.** OpenDerive is an independent, open-source rebuild inspired by [Derive](https://www.derivenotes.com/). It is not affiliated with or endorsed by Derive's developers, and contains none of Derive's code or assets. See [DISCLAIMER.md](DISCLAIMER.md).

## Features
- **Step checking as you write.** Each line of algebra or calculus is checked against the line before it by a small built-in computer-algebra engine. A wrong step shows an underline, a cross and a hint, and right steps can show a tick. The mistake log keeps the errors you made, so you can come back to them.
- **Pressure-sensitive ink.** Stabilised strokes with variable width, shape snapping (hold the pen still), scribble-to-erase, lasso, pen-button tool switching, and paged or endless pages.
- **Offline handwriting reader.** A point-cloud recogniser reads neat single-line maths on your Mac, and you can teach it your handwriting.
- **Graphs.** Graph blocks plot explicit, implicit, polar and parametric curves, inequalities, points and 3D surfaces, and find where curves cross. They also fit regression curves to data tables, choosing the model automatically.
- **Search and related pages.** Hybrid keyword and meaning search across all your notes, a map of related pages, and "Ask your notes". It answers with citations when an AI is connected, and points you to the matching pages when it isn't.
- **Practice exams.** Questions generated from the topics in a notebook, each with a worked solution.
- **Code blocks.** Run Python or JavaScript with the interpreter installed on your Mac, or evaluate maths directly.
- **Import.** Write on top of PDFs. Bring in OneNote sections (`.one`) and Goodnotes documents (`.goodnotes`), with the Goodnotes handwriting kept as real ink.
- **Export.** LaTeX, PDF, SVG and PNG.
- **Four themes:** light, dark, sepia and high contrast.

## Install
```sh
brew trust henriqueprodr/tap   # once: Homebrew asks you to trust third-party taps
brew install --cask henriqueprodr/tap/openderive
```
Or download the latest `.zip` from [Releases](https://github.com/Henriqueprodr/OpenDerive/releases/latest) and drag **OpenDerive.app** to Applications.

**First launch:** builds are ad-hoc signed, not notarized. macOS will say it "can't verify the developer". Right-click the app → **Open** → **Open**, or run:
```sh
xattr -dr com.apple.quarantine /Applications/OpenDerive.app
```

## Permissions
OpenDerive needs no special macOS permissions. It only opens files you choose in a file dialog, or files you open with it.

## AI connections (optional)
Settings → **Connections** chooses what reads your handwriting and explains mistakes:

| Option | What it uses | What leaves your Mac |
|---|---|---|
| **Claude Code** (default) | the `claude` command you're already signed in to (`claude auth login`), so usage counts against your Claude plan | an image of the line of working plus the tutor prompt, sent by `claude` |
| **ChatGPT (Codex)** | the `codex` command you're already signed in to | the same, sent by `codex` |
| **API key** | your own Anthropic API key, typed into Settings | the same, sent to `api.anthropic.com` |
| **Built-in reader only** | nothing | nothing |

If the chosen option isn't available (the CLI isn't installed or you're signed out), OpenDerive falls back to the built-in reader. OpenDerive never reads or stores your Claude or ChatGPT credentials. It runs the CLI and asks it for its login status. To list Codex's models it reads `~/.codex/models_cache.json`.

Environment variables:
- `OPENDERIVE_CLAUDE_PATH` / `OPENDERIVE_CODEX_PATH` point at a specific `claude` / `codex` binary.
- `OPENDERIVE_DATA_DIR` keeps the library in another folder (useful for demos and tests).

## Privacy
- Your notes are one JSON file: `~/Library/Application Support/OpenDerive/library.json`. Settings → Account → **Download backup** saves a copy anywhere.
- The API key, if you use one, is stored in that same file.
- Nothing is sent anywhere unless you connect an AI (see above). There's no analytics, no account and no update check.

## Build from source
Requirements: macOS 11+, Xcode command line tools, and [Rust](https://rustup.rs) stable.
```sh
git clone https://github.com/Henriqueprodr/OpenDerive.git
cd OpenDerive/app
cargo test
sh bundle.sh               # → app/OpenDerive.app (this Mac's architecture)
sh bundle.sh --universal   # Apple silicon + Intel
```
Signing defaults to ad hoc. To sign with your own identity: `CODESIGN_IDENTITY="Apple Development: …" sh bundle.sh`.

Developer flags: `--selftest` prints checks of the maths engines; `--screenshot out.png` renders the sample library and quits.

How every feature works, with the maths and constants behind it, is in [docs/HOW_IT_WORKS.md](docs/HOW_IT_WORKS.md). The same document is in the app under ⋯ → **How OpenDerive works**.

## Contributing
See [CONTRIBUTING.md](CONTRIBUTING.md). Bugs and ideas go in [Issues](https://github.com/Henriqueprodr/OpenDerive/issues).

## Credits
IBM Plex Sans and STIX Two Text (SIL Open Font License), egui/eframe, and the other crates listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The Goodnotes ink reader follows community documentation of the format ([docs/goodnotes-ink-format.md](docs/goodnotes-ink-format.md)).

## License
MIT © 2026 Henrique Rodrigues
