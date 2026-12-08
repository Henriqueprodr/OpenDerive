# Third-party notices

## Fonts (bundled in the app)
| Name | Source | Licence | Files |
|---|---|---|---|
| IBM Plex Sans 3.006 (Regular, Medium, SemiBold), unmodified | [IBM/plex](https://github.com/IBM/plex) | SIL Open Font License 1.1, Reserved Font Name "Plex" | `app/assets/fonts/IBMPlexSans-*.ttf`, licence `app/assets/fonts/IBMPlexSans-OFL.txt` |
| STIX Two Text (static instances at weights 400/500/600) | [stipub/stixfonts](https://github.com/stipub/stixfonts) | SIL Open Font License 1.1, Reserved Font Name "TM Math" | `app/assets/fonts/STIXTwoText-*.ttf`, licence `app/assets/fonts/STIXTwoText-OFL.txt` |
| egui default fonts (Ubuntu Light, Hack, Noto Emoji, emoji-icon-font) | via the `epaint_default_fonts` crate | Ubuntu Font Licence 1.0, MIT, OFL 1.1 | compiled in by egui |

When it is present, the app also uses the system San Francisco font from macOS as a fallback for symbols. It is read at runtime and is not shipped.

## Rust crates (direct dependencies)
| Crate | Licence | Repository |
|---|---|---|
| eframe / egui | MIT OR Apache-2.0 | https://github.com/emilk/egui |
| serde, serde_json | MIT OR Apache-2.0 | https://github.com/serde-rs |
| rfd | MIT | https://github.com/PolyMeilex/rfd |
| image | MIT OR Apache-2.0 | https://github.com/image-rs/image |
| ureq | MIT OR Apache-2.0 | https://github.com/algesten/ureq |
| base64 | MIT OR Apache-2.0 | https://github.com/marshallpierce/rust-base64 |
| zip | MIT | https://github.com/zip-rs/zip2 |
| hayro (PDF rendering) | Apache-2.0 OR MIT | https://github.com/LaurenzV/hayro |
| onenote_parser | MPL-2.0 | https://github.com/msiemens/onenote.rs |
| typed-path | MIT OR Apache-2.0 | https://github.com/chipsenkbeil/typed-path |
| raw-window-handle | MIT OR Apache-2.0 OR Zlib | https://github.com/rust-windowing/raw-window-handle |
| objc2, objc2-foundation | MIT | https://github.com/madsmtm/objc2 |

The transitive dependencies are under permissive licences (MIT, Apache-2.0, BSD, Zlib, ISC, Unicode-3.0, BSL-1.0, CDLA-Permissive-2.0) or MPL-2.0. To list them all, run `cargo metadata` or `cargo about` in `app/`.

## Algorithms and documentation
- $P point-cloud recogniser: Vatavu, Anthony & Wobbrock, *Gestures as Point Clouds* (ICMI 2012). Reimplemented from the paper.
- Stroke outlines in the style of [perfect-freehand](https://github.com/steveruizok/perfect-freehand) (MIT). Reimplemented; no code copied.
- Goodnotes ink format: community documentation, credited in [docs/goodnotes-ink-format.md](docs/goodnotes-ink-format.md).
