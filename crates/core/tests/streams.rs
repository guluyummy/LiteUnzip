#![cfg(any(target_os = "linux", target_vendor = "apple"))]

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use zip_names::{ArchiveFormat::*, ExtractOptions, detect_format, extract_archive, list_archive};

fn sandbox() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

fn pack(ext: &str, bytes: &[u8]) -> Vec<u8> {
    match ext {
        "tar" => bytes.to_vec(),
        "xz" | "txz" | "tar.xz" => {
            let mut encoder = xz2::write::XzEncoder::new(Vec::new(), 1);
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        "bz2" | "tbz" | "tbz2" | "tar.bz2" => {
            let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        _ => {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
    }
}

fn tarball(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for &(name, kind, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_entry_type(tar::EntryType::new(kind));
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        builder.append(&header, data).unwrap();
    }
    builder.into_inner().unwrap()
}

fn preview(path: &Path, dest: &Path) -> ExtractOptions<'static> {
    let opts = ExtractOptions {
        dry_run: true,
        ..Default::default()
    };
    let plan = extract_archive(path, dest, &opts, |_, _| true).unwrap();
    assert!(!dest.exists());
    ExtractOptions {
        selected_paths: Some(plan.paths),
        ..Default::default()
    }
}

#[test]
fn named_folder_uses_compound_stem_and_retains_metadata() {
    let dir = sandbox();
    let path = dir.path().join("sample.tar.gz");
    let dest = dir.path().join("out");
    let bytes = tarball(&[("sample/sample/._data", b'0', b"meta")]);
    fs::write(&path, pack("tar.gz", &bytes)).unwrap();
    let mut options = ExtractOptions {
        named_folder: true,
        filter_metadata: false,
        dry_run: true,
        ..Default::default()
    };
    let plan = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
    assert_eq!(plan.paths, [PathBuf::from("sample/._data")]);
    options.dry_run = false;
    assert_eq!(
        plan,
        extract_archive(&path, &dest, &options, |_, _| true).unwrap()
    );
    assert_eq!(fs::read(dest.join(&plan.paths[0])).unwrap(), b"meta");
}

#[test]
fn combinations_preserve_full_preview_wrapper_and_budget() {
    let bytes = tarball(&[
        ("./", b'5', b""),
        ("./a", b'0', b"one"),
        ("b/c", b'0', b"two"),
    ]);
    for (ext, format) in [
        ("tar", Tar),
        ("tar.gz", TarGz),
        ("tgz", TarGz),
        ("tar.xz", TarXz),
        ("txz", TarXz),
        ("tar.bz2", TarBz2),
        ("tbz", TarBz2),
        ("tbz2", TarBz2),
        ("gz", TarGz),
    ] {
        let dir = sandbox();
        let path = dir.path().join(format!("example.{ext}"));
        let dest = dir.path().join("out");
        fs::write(&path, pack(ext, &bytes)).unwrap();
        assert_eq!(detect_format(&path).unwrap(), format);
        assert_eq!(list_archive(&path, None).unwrap().names, ["a", "b/c"]);
        let mut opts = preview(&path, &dest);
        let paths = opts.selected_paths.as_mut().unwrap();
        assert_eq!(
            *paths,
            [PathBuf::from("example/a"), PathBuf::from("example/b/c")]
        );
        paths.remove(0);
        opts.max_entries = 2;
        assert!(extract_archive(&path, &dest, &opts, |_, _| true).is_err());
        opts.max_entries = 3;
        opts.max_bytes = 5;
        assert!(extract_archive(&path, &dest, &opts, |_, _| true).is_err());
        assert!(!dest.exists());
        opts.max_bytes = 6;
        let plan = extract_archive(&path, &dest, &opts, |_, _| true).unwrap();
        assert_eq!(plan.paths, opts.selected_paths.unwrap());
        assert_eq!(plan.total_bytes, 3);
        assert_eq!(fs::read(dest.join("example/b/c")).unwrap(), b"two");
        assert!(!dest.join("example/a").exists());
    }
}

#[test]
fn standalone_checksum_limits_cancellation_and_publication() {
    for (ext, format) in [("gz", Gz), ("xz", Xz), ("bz2", Bz2)] {
        let dir = sandbox();
        let path = dir.path().join(format!("a.txt.{ext}"));
        let dest = dir.path().join("out");
        let data = vec![42; 200000];
        let mut bytes = pack(ext, &data);
        fs::write(&path, &bytes).unwrap();
        assert_eq!(detect_format(&path).unwrap(), format);
        let mut opts = preview(&path, &dest);
        assert_eq!(
            opts.selected_paths.as_deref().unwrap(),
            [PathBuf::from("a.txt")]
        );
        opts.max_bytes = 100;
        assert!(extract_archive(&path, &dest, &opts, |_, _| true).is_err());
        opts.max_bytes = data.len() as u64;
        let mut calls = 0;
        assert!(
            extract_archive(&path, &dest, &opts, |_, _| {
                calls += 1;
                calls < 3
            })
            .is_err()
        );
        assert!(!dest.exists());
        assert!(extract_archive(&path, &dest, &opts, |done, _| done == 0).is_err());
        assert!(!dest.exists());
        extract_archive(&path, &dest, &opts, |_, _| true).unwrap();
        assert_eq!(fs::read(dest.join("a.txt")).unwrap(), data);
        bytes.pop();
        fs::write(&path, bytes).unwrap();
        assert!(list_archive(&path, None).is_err());
    }
}

#[test]
fn long_names_pax_overrides_and_truncation() {
    let dir = sandbox();
    let path = dir.path().join("long.tar");
    let long = "文".repeat(60);
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(1);
    builder.append_data(&mut header, &long, &b"x"[..]).unwrap();
    builder
        .append_pax_extensions([("path", b"folder/file".as_slice())])
        .unwrap();
    builder
        .append_data(&mut header, "short", &b"y"[..])
        .unwrap();
    let mut bytes = builder.into_inner().unwrap();
    fs::write(&path, &bytes).unwrap();
    assert_eq!(
        list_archive(&path, None).unwrap().names,
        [long, "folder/file".into()]
    );
    bytes.pop();
    fs::write(&path, bytes).unwrap();
    assert!(list_archive(&path, None).is_err());
    let mut builder = tar::Builder::new(Vec::new());
    builder
        .append_pax_extensions([("path", b"../outside".as_slice())])
        .unwrap();
    builder.append_data(&mut header, "safe", &b"x"[..]).unwrap();
    fs::write(&path, builder.into_inner().unwrap()).unwrap();
    assert!(list_archive(&path, None).is_err());
}

#[test]
fn unsafe_unselected_entries_and_corrupt_trailers_never_publish() {
    let dir = sandbox();
    let path = dir.path().join("example.tgz");
    let dest = dir.path().join("out");
    for (name, kind) in [
        ("../escape", b'0'),
        ("/absolute", b'0'),
        ("x", b'1'),
        ("x", b'2'),
        ("x", b'3'),
        ("x", b'4'),
        ("x", b'6'),
        ("x", b'S'),
        ("a", b'0'),
        ("a/b", b'0'),
    ] {
        let bytes = tarball(&[("a", b'0', b"hello"), (name, kind, b"")]);
        fs::write(&path, pack("gz", &bytes)).unwrap();
        for dry_run in [true, false] {
            let opts = ExtractOptions {
                dry_run,
                selected_paths: Some(vec![]),
                ..Default::default()
            };
            assert!(extract_archive(&path, &dest, &opts, |_, _| true).is_err());
        }
    }
    let mut bytes = pack("gz", &tarball(&[("a", b'0', b"hello")]));
    bytes.pop();
    fs::write(&path, bytes).unwrap();
    assert!(extract_archive(&path, &dest, &Default::default(), |_, _| true).is_err());
    assert!(!dest.exists());
}
