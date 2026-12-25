<!-- tone-ui:start -->
## Tone UI v1.3 Guardrails (SSOT: https://tonenote.chendahuang.com)

- **P0 (Veto)**: `P0-01` Cut non-essentials · `P0-02` 1 concern/screen · `P0-03` Work first; silent defaults · `P0-04` Space > borders; overlay glass · `P0-05` 1 CTA; 90/9/1 · `P0-06` Icons/form before prose · `P0-07` No filler/`01 ·`/`Acme`; `<Verb> <Obj>`.
- **P1 (Floor)**: `P1-08` `⌘K`/`Esc`/`Delete`≠`Remove` · `P1-09` `<=250ms` top-align `tabular-nums` · `P1-10` No `alert`/`confirm`, Undo · `P1-11` AA `>=12px` `.tone-focus` `44px` `16px` IME.
- **Context**: Run `node ~/.agents/skills/tone-ui/scripts/tone.mjs start` | `lite` | `principles` (caps: <=2 L1/8KB, <=4 APIs/10KB, 1 recipe). Never dump `tokens.css`/`docs/*`.
- **Redlines**: `--tone-*` only, `400/500/600`, `>=12px`, no `transition-all`/`@radix-ui/*`/`asChild`, no raw controls (`TONE-019`) or nested cards (`TONE-020`).
- **Gate**: `node ~/.agents/skills/tone-ui/scripts/tone.mjs audit src/ --align --receipt` (`MUST: 0`, `TONE-001`–`TONE-024`) + `verify --review-pack --motion`.
<!-- tone-ui:end -->

## Project Overview (`轻解压` / `LiteUnzip`)

macOS-only Rust 2024 Cargo workspace for safe, encoding-aware archive preview and extraction (**ZIP**, **7z**, **RAR / multi-volume RAR**, **TAR**, **GZ**, **XZ**, **BZ2**, and compressed TAR). Source archives are never modified; existing files/directories are never overwritten or merged.

### Workspace Map

- `crates/core` (`zip-names`):
  - `src/lib.rs`: Format detection (`ArchiveFormat`), `list_archive`, `HeaderPasswordRequired`.
  - `src/scoring.rs`: Multi-candidate ZIP filename encoding scoring and ambiguity detection.
  - `src/extract.rs`: Unified planning, path & symlink validation (`checked_path`, `checked_symlink_target`), macOS bundle wrapping, metadata filtering (`__MACOSX`, `.DS_Store`, `._*`), size/entry budgets, and safe staging/publish orchestration.
  - `src/extract/{zip_backend,seven,rar,streams,output}.rs`: Format backends and `NOFOLLOW`/`NOREPLACE` staging publisher (with macOS bundle suffix-preserving collision numbering, safe `+x` restoration, and deferred intra-archive relative symlinks).
- `crates/cli` (`zip-list`, default member): CLI for listing, `--dry-run` preview, `--select`, hidden/stdin password, progress, and Ctrl+C cancellation.
- `crates/gui` (`zip-gui`, `eframe/egui 0.33` native macOS desktop app):
  - `src/main.rs`: Entrypoint (`440×310` compact window, `380×260` min) + AppKit file-open listener (`mac_open.rs`).
  - `src/state.rs`: `Window` state machine, batch queue coordination, actions, and pre-formatted display caches.
  - `src/i18n.rs`: Bilingual UI localization (`Language::{Zh, En}`).
  - `src/preferences.rs`: Persistent preferences and native independent macOS Preferences window (`show_viewport_immediate`, 520px 2-column layout, live Theme/Language switching).
  - `src/tree.rs` & `src/queue.rs`: Pre-lowercased searchable directory tree with incremental selection and multi-archive queue.
  - `src/tone.rs`: Tone UI v1.3 native theme bridge (`native` + `desktop` stack, Light/Dark palettes, geometry, `>=12px` typography).
  - `src/fonts.rs`: Zero-CDN self-hosted / system-native bilingual font loader with dynamic `optical_offset`.
  - `src/icons.rs`: Unified `1.3px`–`1.5px`-stroke vector icons via `egui::Painter`.
  - `src/views/{mod,empty,preview,unlock,footer}.rs`: Empty dropzone, preview workspace, encrypted-header unlock card, and compact bottom action bar.
  - `src/job.rs`: Background worker thread, atomic progress, and cooperative cancellation.

### Engineering Invariants

- Never bypass `output::Stage` (`NOFOLLOW` + `NOREPLACE` atomic publish) or `checked_path` when adding archive backends.
- Keep `zip` exact version pinned (`=9.10.0`) because `ZipIterable` is an unstable API.
- Never log passwords or pass passwords via CLI arguments; keep `Zeroizing` in GUI/CLI.
- Keep GUI controls left-aligned (avoid `ui.add_sized` centering on labels), maintain `>=12px` font floor, and keep zero remote font hotlinking.

### Verification Commands

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p zip-gui -- tests/corpus/ambiguous_gbk.zip
sh crates/gui/package-macos.sh
```
