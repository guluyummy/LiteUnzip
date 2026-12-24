# LiteUnzip local patch

Source: crates.io `unrar-ng` 0.7.7, SHA-256 `9ff7a01700c732826b5a3414f911cb72015642ebdf16566f2e88b36d5dc49aec`. The workspace selects this copy through `[patch.crates-io]`. The native `unrar-ng-sys` dependency remains unchanged.

In `src/open_archive.rs`, libunrar's volume notification passes a pointer to a variable-length name. Copying 2048 wide characters can read past the end. The per-entry API never consumes that name. Handle both volume messages by returning -1 on a request for a missing volume and 0 on notification. Only data messages need to access the output buffer. Skip zero-length chunks and reject invalid pointers or negative sizes before constructing a slice.

`OpenArchive::read_chunks` uses the same per-entry callback and `RAR_TEST` to stream borrowed bytes without writing archive paths. A rejected chunk returns -1 to libunrar. Callback panics resume only after the DLL returns and the callback is detached. The core backend forwards at most 64 KiB per synchronous handoff and waits for successful native completion before signalling EOF. Run the ignored `rar5_streaming_memory` test directly under `/usr/bin/time -l` with `RAR_TEST_MIB=8` and `RAR_TEST_MIB=256` to compare peak RSS without measuring Cargo.

When updating, check upstream's `Internal::callback` before removing this override. Run `cargo test --workspace --locked` with default scheduling and with `RUST_TEST_THREADS=1`. Both `multivolume_rar5` cases must preview without writing and reconstruct both files correctly.
