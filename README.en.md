# LiteUnzip (轻解压)

[简体中文](README.md) · [English](README.en.md)

macOS only. Preview archives before extraction, fix garbled CJK ZIP filenames, and safely extract ZIP, 7z, RAR (including multi-volume & SFX), TAR, GZ, XZ, BZ2, and compressed TAR archives. Features a bilingual Chinese/English UI and a native standalone Preferences window.

Current versions: desktop app `zip-gui` **v0.10.0**, CLI `zip-list` and core library `zip-names` `v0.6.0`.

### Download

Download the artifact matching your Mac's architecture from a successful **Release** workflow run in GitHub Actions. Unzip the outer Actions archive, double-click `LiteUnzip-v<version>-macOS-<arch>.zip`, and drag `轻解压.app` to **Applications**. GitHub's **Source code (zip)** contains source code only. The current workflow builds Apple Silicon (`arm64`) only and does not include an Intel slice. Builds use ad-hoc signing by default and are not Apple-notarized, so macOS Gatekeeper may block launching them. Only run builds from sources you trust.

## macOS Desktop App

The desktop app lives in `crates/gui`, renders with `eframe`/`egui`, and uses `rfd` for native file/folder pickers. Both GUI and CLI share the `zip-names` core library. Running `cargo run -- …` directly launches the CLI. Run these commands from the workspace root for development and testing:

```sh
cargo run --locked -p zip-gui
cargo run --locked -p zip-gui -- tests/corpus/ambiguous_gbk.zip
cargo test --locked -p zip-gui
```

On macOS, run `sh crates/gui/package-macos.sh`, then double-click `target/release/轻解压.app` in Finder. The bundle is built for the local machine with ad-hoc signing (not notarized). `cargo clean` removes the generated app bundle.

1. Drop one or more archives onto the window or click **Choose Files**. By default each archive extracts next to itself; click **Change** to set a shared output folder for the queue. Previewing never writes extracted files.
2. Expand the directory tree, search files or folders, and check the items to extract. Search only filters the view; checkboxes apply only to the current archive. For ZIP archives, switch encodings in the **Encoding** dropdown (for example, on `ambiguous_gbk.zip`, switching to GBK changes `©.txt` to `漏.txt`). 7z and RAR use native Unicode filenames from their backends, so the ZIP encoding selector is hidden.
3. For encrypted content, enter the password in the inline password field. For 7z or RAR archives with encrypted headers (filenames), enter the password and click **Unlock** first.
4. Click **Extract**, **Extract Selected**, or **Extract All**. Speed and ETA are estimates. Batch jobs run sequentially, and RAR/split volumes from the same folder are automatically grouped. You can skip the current job or cancel all pending jobs; already-completed outputs are preserved. Expand the queue menu to inspect failures or reveal completed outputs in Finder.

Open **Preferences** (`⌘,`) to launch the native standalone settings window. Live-switch appearance (**System** / **Light** / **Dark**) and UI language (**中文** / **English**), and persist default output directory, ZIP encoding, metadata filtering, duplicate folder collapsing, and post-extraction actions (open folder / close window). Preferences are saved to `~/Library/Application Support/local.zipnames.gui/preferences`. The UI uses system CJK fonts by default; set `ZIP_GUI_FONT` to a CJK-capable TTF, OTF, or TTC file if needed. If no suitable font is found, the app alerts and exits.

### Finder "Open With" and Quick Actions

The app registers as an alternate viewer for supported archive formats. To change the default app for a format, select a sample file in Finder, choose **Get Info → Open with**, select **轻解压**, and click **Change All…**. macOS may manage associations per extension.

After installing the app, run `zsh -f crates/gui/quick-actions/build.zsh --install` from the repository root to install four optional Quick Actions into `~/Library/Services`. Use **用轻解压打开** ("Open with LiteUnzip") when you need passwords or encoding selection. Direct extraction actions invoke the bundled `Contents/Helpers/zip-list` using CLI defaults (ignoring GUI preferences) and stop on error. See [Finder Quick Actions](crates/gui/quick-actions/README.md) for coexistence, conflict handling, and uninstallation.

## CLI & Streaming Formats

Pass an archive path directly or use `list` to print filenames only. Only `extract` without `--dry-run` writes files. Source archives are never modified.

```sh
cargo run --locked -- list archive.tar.xz
cargo run --locked -- extract archive.tar.gz --dry-run -d output
cargo run --locked -- extract log.txt.bz2 -d output
```

Standalone GZ, XZ, and BZ2 files extract with their final extension stripped. Compressed TAR archives support `.tar.gz`, `.tgz`, `.tar.xz`, `.txz`, `.tar.bz2`, `.tbz2`, etc. Format detection checks magic bytes, extensions, and TAR headers; mismatched extensions may fail to parse. TAR accepts UTF-8 paths, regular files, directories, and safe intra-archive relative symlinks, while rejecting escaping/absolute symlinks, hard links, sparse files, and special files. Limited GNU long names and local PAX headers are supported (up to 64 KiB per extension header). XZ decoder memory is capped at 128 MiB. Plain `.tar` preview skips file payloads directly; compressed streams must be scanned through, and unselected TAR entries still count against the total byte limit.

## 7z Quick Start

```sh
cargo run -- list archive.7z
cargo run -- extract archive.7z --dry-run -d output
cargo run -- extract archive.7z --progress -d output
```

7z is read with pure-Rust `sevenz-rust2` with no external binaries at runtime. Native names use UTF-16LE (preserving CJK and emoji). `--encoding` applies only to ZIP. Solid archives share compressed blocks, so skipped metadata entries inside a solid block still need to be decoded in order to reach later files.

## RAR & Multi-Volume Archives

Drop a `.rar` file or pick one via **Choose Files**. Content-only encryption still previews filenames; enter the password when extracting. Encrypted headers require unlocking preview first. On the CLI, plain `list` cannot read encrypted headers—use `extract --dry-run --password` instead.

```sh
cargo run --locked -- list archive.rar
cargo run --locked -- extract archive.rar --dry-run -d output
cargo run --locked -- extract archive.rar -d output
cargo run --locked -- extract encrypted.rar --dry-run --password -d output
cargo run --locked -- extract encrypted.rar --password -d output
cargo run --locked -- extract archive.part1.rar --dry-run -d output
cargo run --locked -- extract archive.part1.rar -d output
```

Keep original filenames for multi-volume sets and place all parts in the same folder—whether `archive.part1.rar`, `archive.part2.rar` (including WinRAR self-extracting SFX first volumes `.part01.rar`/`.exe`) or generic numeric splits (`.7z.001`, `.zip.001`, `.tar.gz.001`, etc.). Opening any volume automatically locates the first part. If a volume is missing, supply the missing part rather than extracting parts individually. The desktop app defaults to `256 GiB` / `500,000` entries to support large game and disk-image split archives. A [local patch](vendor/unrar-ng-0.7.7/PATCH.md) fixes a crash when advancing across RAR5 volumes—keep the `vendor` directory intact when building.

## Core Library API

`zip_names::detect_format` returns the detected `ArchiveFormat`, including standalone compressed streams and compressed TAR. `list_archive` lists entries uniformly, and `extract_archive` accepts `ExtractOptions` for dry-run preview, password, and resource limits. The progress callback receives `(bytes_written, total_bytes)` and returns `false` to request cancellation. Existing ZIP-specific functions remain available.

```rust
use std::path::Path;
use zip_names::{ExtractOptions, extract_archive, list_archive};

fn preview(path: &Path) -> anyhow::Result<()> {
    let listing = list_archive(path, None)?;
    let options = ExtractOptions { dry_run: true, ..Default::default() };
    let plan = extract_archive(path, Path::new("output"), &options, |_, _| true)?;
    println!("{} entries, {} bytes planned", listing.names.len(), plan.total_bytes);
    Ok(())
}
```

## Preview & Extraction

```sh
cargo run -- list tests/corpus/mixed.zip
cargo run -- extract tests/corpus/mixed.zip --dry-run -d target/demo
cargo run -- extract tests/corpus/mixed.zip -d target/demo
cargo run -- extract tests/corpus/ambiguous_gbk.zip --encoding gbk -d target/demo
cargo run -- extract --help
```

`-d` or `--dir` sets the output parent directory (defaults to the archive's folder). `--dry-run` prints entry count, declared unpacked bytes, skipped metadata count, and exact output paths without creating directories. Preview does not guarantee payload integrity; extraction re-checks the destination, so final paths may differ if disk state changes.

- `--select` can be repeated. Preview first, strip the output parent prefix, and pass exact relative paths (e.g., for `output/Trip/Photos/a.jpg`, pass `-d output --select 'Trip/Photos/a.jpg'`). Directory entries select only themselves. Keep the same destination and options; re-preview if numbering changes. Selective extraction still validates the full archive and preserves wrapper folders.
- `--collapse-duplicate-dirs` collapses consecutive single-child directories that share the top-level folder's name. `--named-folder` always wraps output under the archive's stem, reusing a matching root directory. Existing targets are still numbered separately.
- `--keep-metadata` (alias `--no-filter-metadata`) retains the macOS metadata files skipped by default.

| Archive layout | Output |
|---|---|
| Single file `report.pdf` | `report.pdf` directly |
| `Photos/a.jpg` and `Photos/b.jpg` | `Photos/` without an extra wrapper |
| `Trip.zip` with `Photos/` and `notes.txt` | Wrapped together inside `Trip/` |
| `Demo.app.zip` with only `Contents/...` | Wrapped back into `Demo.app/Contents/...` |
| Existing `report.pdf`, `Photos/`, or `Demo.app` | `report (1).pdf`, `Photos (1)/`, or `Demo (1).app` (preserves macOS bundle extension; never merges or overwrites) |

Planning and extraction share repaired paths. `__MACOSX`, `.DS_Store`, and `._*` metadata entries are skipped by default; ordinary empty directories are preserved, and executable bits (`+x`) on regular files are safely restored (stripping SUID/SGID and group/world write bits). ZIP and TAR permit safe intra-archive relative symlinks (created after all regular files are staged, supporting macOS `.app` Framework layouts) while strictly rejecting absolute symlinks, escaping `..` symlinks, duplicate paths, file/directory conflicts, and path traversal.

### Encryption, Progress & Cancellation

```sh
cargo run -- extract archive.zip --dry-run
cargo run -- extract archive.zip --password -d output
cargo run -- extract archive.zip --max-bytes 2GiB --max-entries 5000 --progress
```

- `--password` prompts without echo and never takes the password as a CLI argument. For automation, `--password-stdin` reads one line from stdin (preserving spaces, trimming trailing LF/CRLF). Use at most one of the two. One password is shared per archive. ZIP previews skip password prompts. Encrypted 7z and RAR headers require `cargo run -- extract archive.7z --dry-run --password` (UTF-8 password for 7z). Preview does not verify payloads.
- Terminals show byte-based progress on stderr by default. Pass `--progress` to force progress when redirected, or `--no-progress` to hide it. Reaching 100% only means data transfer finished—check the exit code to confirm publication succeeded.
- Press Ctrl+C while extracting to request cancellation. Execution stops at the next checkpoint, cleans up staging files, and exits with code 130. Published outputs cannot be undone.
- `--max-bytes` takes a non-negative integer with optional unit (`B`, `KiB`, `MiB`, `GiB`). `--max-entries` counts every entry including filtered metadata. Both apply to the current run only.

### Safety Boundaries

- Preview and extraction support macOS only. ZIP supports Stored and Deflate entries, including WinZip AES and legacy ZipCrypto encryption. CLI defaults allow up to 100,000 entries, a 64 MiB central directory tail, and 8 GiB declared output. Paths are capped at 128 segments, 4,096 bytes total, and 255 bytes per segment (filesystems may be stricter).
- 7z supports common solid and non-solid LZMA/LZMA2 archives, Copy, and AES encryption. Header parsing and each decoder dictionary/model have independent 128 MiB budgets (total process RSS may be higher). Standalone blocks containing only filtered metadata are skipped without prompting for passwords or validating payloads. Metadata decoded inside a shared solid block still counts toward `--max-bytes`, though preview/progress count only retained output. Generic numeric split archives (`.7z.001`, etc.) are supported; unsupported codecs are not handled.
- RAR uses `unrar-ng`. Decoded data streams to disk in chunks up to 64 KiB, allowing single files larger than 1 GiB within `--max-bytes` (default 8 GiB CLI / 256 GiB GUI). Written length is checked continuously and verified against the declared size at EOF. Chunk size is not a process RSS cap. Successful preview does not guarantee a correct password, complete volumes, or intact payloads.
- Output paths use `/` separators. The RAR backend normalizes backslashes to `/` first; common path validation rejects any remaining backslashes or colons. Output parent directories cannot traverse symlinks—use real paths on macOS if a system path is a symlink.
- Extraction stages inside the output parent directory, verifies lengths and checksums where provided, and publishes exclusively with `NOREPLACE`. If every entry in a ZIP or 7z archive is filtered out, no output directory is created and payloads are not read. Normal failures clean up staging files and newly created empty parent directories; forced termination or power loss may leave a staging directory behind. Preview does not reserve output names or check available disk space.

## Running from the Workspace Root

```sh
cargo run -- tests/corpus/short_gbk.zip
cargo run -- tests/corpus/ambiguous_gbk.zip
cargo run -- --encoding gbk tests/corpus/ambiguous_gbk.zip
cargo run -- --encoding utf-8 tests/corpus/ambiguous_gbk.zip
cargo run -- --encoding big5 tests/corpus/big5.zip
cargo run -- --encoding shift_jis tests/corpus/sjis.zip
cargo run -- --help
```

Replace the sample path with your own ZIP file (quote paths containing spaces).

## ZIP Filename Resolution Order

1. If ZIP general-purpose flag bit 11 declares UTF-8, decode the entry name as UTF-8.
2. Otherwise inspect the central-directory Info-ZIP Unicode Path extra field (`0x7075`). It must have version 1, a CRC32 matching the raw name bytes, and strict UTF-8 bytes; invalid fields fall back to the raw name.
3. All remaining entries use `--encoding` if supplied, or a single archive-wide encoding chosen by combining `chardetng` hints with multi-candidate scoring (evaluating script distribution and suspicious characters—for instance, GBK bytes for `图片` can also decode as UTF-8 `ͼƬ`, which mixes unrelated scripts).

Stdout keeps the encoding on line 1 followed by one filename per line. When candidates are close, stderr lists the chosen encoding and alternatives while exiting 0. Library callers can inspect `Listing.ambiguous` (chosen encoding first). Manual encoding skips scoring without overriding explicit UTF-8 declarations from steps 1–2. Archives mixing multiple legacy encodings may not be fully repaired in one pass.

## Actions Build & Signing

The **Release** workflow supports manual dispatch and `v*` tag pushes. It verifies the commit and version, checks the vendored RAR crate and SHA-256 of `open_archive.rs`, runs the workspace test suite, and verifies single-threaded opening of RAR5 from both first and second volumes. When updating the patch, audit the source and update the digest in the workflow. CI runs on native `aarch64-apple-darwin` (`macos-15`), verifies GUI and helper architectures, extracts the final ZIP to verify signatures, and reads a test archive using the bundled helper. It uploads Actions artifacts only and does not create a GitHub Release.

Manual runs accept a `signing` input. Enable signing secrets only on trusted commits, stored in GitHub Actions Secrets:

| Mode | Behavior & Configuration |
|---|---|
| `adhoc` (default, also used for tags) | Uses the packaging script's ad-hoc signature; no secrets required. |
| `developer-id` | Requires `MAC_CERT_P12_BASE64` (base64-encoded Developer ID Application `.p12` with private key) and `MAC_CERT_PASSWORD`. Imports into a temporary keychain, signs the helper then the app with hardened runtime and timestamp. |
| `notarize` | Also requires App Store Connect API key `ASC_KEY_BASE64` (base64 `.p8`), `ASC_KEY_ID`, and `ASC_ISSUER_ID`. Submits to Apple, waits for acceptance, staples the ticket, and re-archives. |

When `developer-id` or `notarize` is requested explicitly, missing secrets or verification failures abort the build.

## Tests & Corpus

```sh
cargo test --workspace --locked
cargo build --locked
python3 tests/corpus/check.py target/debug/zip-list
```

ZIP samples in `tests/corpus` are synthesized by this project with empty file payloads. Running Rust tests requires only the committed ZIPs (no Python needed). To regenerate samples, run `python3 tests/corpus/generate.py` (uses Python 3 stdlib only and overwrites matching ZIPs and `expected.tsv`).

Each line in `expected.tsv` records the sample name, manual encoding label (`-` if none required), and expected filenames in order. `check.py` reports automatic and manual results separately alongside ambiguity warnings. A case passes only if the process exits 0 and every line matches exactly.

`ambiguous_utf8.zip` and `ambiguous_gbk.zip` are byte-identical: `C2 A9` decodes as UTF-8 `©` or GBK `漏`. Both expectations are scored, so a deterministic detector can match at most one. Rust tests assert both automatic runs agree and warn about ambiguity, and verify manual switching yields each expected name.

## License

Project code is licensed under the [MIT License](LICENSE). Third-party dependencies follow their respective licenses, including UnRAR usage restrictions.
