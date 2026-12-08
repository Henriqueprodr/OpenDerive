# Contributing to OpenDerive

Thanks for helping! Small, focused pull requests are easiest to review.

## Setup
```sh
git clone https://github.com/Henriqueprodr/OpenDerive.git && cd OpenDerive/app
cargo test
sh bundle.sh            # → app/OpenDerive.app
```
To try changes without touching your own notes, point the app at a scratch folder:
`OPENDERIVE_DATA_DIR=$(mktemp -d) app/OpenDerive.app/Contents/MacOS/OpenDerive`.

## Project layout
| Path | What's there |
|---|---|
| `app/src/main.rs` | entry point, command-line flags, tests of launch/export rules |
| `app/src/app.rs`, `shell.rs`, `panels.rs`, `settings_ui.rs` | the UI: editor, sidebar views, panels, Settings |
| `app/src/ink.rs`, `segment.rs`, `gestures.rs` | pen engine, grouping ink into lines, pen gestures |
| `app/src/recognize.rs` | offline handwriting reader ($P recogniser) |
| `app/src/tutor.rs`, `cas.rs` | step checker and its small computer-algebra engine |
| `app/src/graph.rs`, `search.rs`, `practice.rs` | graphs and curve fitting, search, practice exams |
| `app/src/ai.rs`, `claude_cli.rs`, `codex_cli.rs` | optional AI connections |
| `app/src/import.rs`, `goodnotes_ink.rs`, `export.rs` | import (PDF, OneNote, Goodnotes) and export |
| `app/assets/` | bundled fonts and the app icon (`icon/OpenDerive.svg` is the master) |
| `design/icon/` | icon generator (`make.py`) and the variant gallery |
| `docs/HOW_IT_WORKS.md` | every feature's algorithm and constants (also shown in the app) |

## Guidelines
- Run `cargo test` before opening a PR.
- Keep personal data out of commits: no real notes, paths or keys in fixtures or screenshots.
- Describe user-visible changes in `CHANGELOG.md` under *Unreleased*.
- UI changes: include a screenshot or short clip in the PR.
- If you change an algorithm, update its section in `docs/HOW_IT_WORKS.md`.

## Releasing (maintainers)
1. Bump `version` in `app/Cargo.toml`. It's the single source of truth: the bundle's Info.plist and the About page read it. Then move the *Unreleased* notes in `CHANGELOG.md`.
2. `git tag vX.Y.Z && git push origin vX.Y.Z`. The release workflow checks that the tag matches, builds a universal app, and attaches `OpenDerive-X.Y.Z.zip` plus `SHA256SUMS.txt`.
3. Update `version` and `sha256` in `Casks/openderive.rb` in `Henriqueprodr/homebrew-tap` (template: `packaging/homebrew/openderive.rb`).
