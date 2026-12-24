#![cfg(any(target_os = "linux", target_vendor = "apple"))]

use sevenz_rust2::{
    ArchiveEntry, ArchiveWriter, EncoderMethod, SourceReader, encoder_options::AesEncoderOptions,
};
use std::{fs, io::Write, path::Path};
use zip_names::{ArchiveFormat, ExtractOptions, detect_format, extract_archive, list_archive};

fn sandbox() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

fn solid(path: &Path, copy: bool) {
    let mut writer = ArchiveWriter::create(path).unwrap();
    if copy {
        writer.set_content_methods(vec![EncoderMethod::COPY.into()]);
    }
    writer
        .push_archive_entry(ArchiveEntry::new_directory("空"), None::<&[u8]>)
        .unwrap();
    let data = ["one", "metadata", "two"];
    writer
        .push_archive_entries(
            ["甲", "__MACOSX/x", "乙"]
                .map(ArchiveEntry::new_file)
                .to_vec(),
            data.iter()
                .map(|s| SourceReader::new(s.as_bytes()))
                .collect(),
        )
        .unwrap();
    writer
        .push_archive_entry(ArchiveEntry::new_file("empty"), None::<&[u8]>)
        .unwrap();
    writer
        .push_archive_entry(ArchiveEntry::new_file("last"), Some(&b"end"[..]))
        .unwrap();
    writer.finish().unwrap();
}

#[test]
fn selection_preserves_solid_block_budget_and_wrapper() {
    let tmp = sandbox();
    let path = tmp.path().join("solid.7z");
    solid(&path, false);
    let dest = tmp.path().join("out");
    let mut options = ExtractOptions {
        selected_paths: Some(vec![]),
        ..Default::default()
    };
    assert!(
        extract_archive(&path, &dest, &options, |_, _| true)
            .unwrap()
            .paths
            .is_empty()
    );
    assert!(!dest.exists());
    options.selected_paths = Some(vec!["solid/乙".into()]);
    options.max_bytes = 13;
    assert!(extract_archive(&path, &dest, &options, |_, _| true).is_err());
    options.max_bytes = 14;
    let plan = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
    assert_eq!(plan.total_bytes, 3);
    assert_eq!(plan.paths, options.selected_paths.unwrap());
    assert_eq!(fs::read(dest.join("solid/乙")).unwrap(), b"two");
    assert_eq!(fs::read_dir(dest.join("solid")).unwrap().count(), 1);
}

#[test]
fn rar_selection_skips_unselected_payload() {
    // RAR5 stored entries with single-byte variable-length integers.
    let mut bytes = b"Rar!\x1a\x07\x01\0".to_vec();
    fn block(out: &mut Vec<u8>, header: &[u8]) {
        out.extend_from_slice(&crc32fast::hash(header).to_le_bytes());
        out.extend_from_slice(header);
    }
    block(&mut bytes, &[3, 1, 0, 0]);
    for byte in b"ab" {
        block(&mut bytes, &[10, 2, 2, 1, 0, 1, 32, 0, 0, 1, *byte]);
        bytes.push(*byte);
    }
    block(&mut bytes, &[3, 5, 0, 0]);
    let tmp = sandbox();
    let path = tmp.path().join("pair.rar");
    fs::write(&path, bytes).unwrap();
    let dest = tmp.path().join("out");
    let options = ExtractOptions {
        selected_paths: Some(vec!["pair/b".into()]),
        ..Default::default()
    };
    let plan = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
    assert_eq!(plan.paths, options.selected_paths.unwrap());
    assert_eq!(fs::read(dest.join("pair/b")).unwrap(), b"b");
    assert!(!dest.join("pair/a").exists());
}

#[test]
fn solid_order_and_empty_entries_across_blocks() {
    let tmp = sandbox();
    let path = tmp.path().join("bundle.zip");
    let dest = tmp.path().join("out");
    solid(&path, false);
    assert_eq!(detect_format(&path).unwrap(), ArchiveFormat::SevenZ);
    let list = list_archive(&path, None).unwrap();
    assert_eq!(list.encoding, "UTF-16LE");
    assert!(list.ambiguous.is_empty());
    assert_eq!(
        list.names,
        ["空", "甲", "__MACOSX/x", "乙", "empty", "last"]
    );
    assert!(list_archive(&path, Some("utf-8")).is_err());
    let mut options = ExtractOptions {
        encoding: Some("gbk"),
        dry_run: true,
        ..Default::default()
    };
    assert!(extract_archive(&path, &dest, &options, |_, _| true).is_err());
    options.encoding = None;
    let preview = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
    assert!(!dest.exists());
    assert_eq!((preview.skipped, preview.total_bytes), (1, 9));
    assert_eq!(
        preview.paths,
        [
            "bundle/空",
            "bundle/甲",
            "bundle/乙",
            "bundle/empty",
            "bundle/last"
        ]
        .map(std::path::PathBuf::from)
    );
    options.dry_run = false;
    let mut progress = vec![];
    let plan = extract_archive(&path, &dest, &options, |done, total| {
        progress.push((done, total));
        true
    })
    .unwrap();
    assert_eq!(preview, plan);
    assert_eq!(progress.last(), Some(&(9, 9)));
    assert!(progress.windows(2).all(|p| p[0].0 <= p[1].0));
    assert!(dest.join("bundle/空").is_dir());
    assert!(!dest.join("bundle/__MACOSX").exists());
    for (name, value) in [("甲", "one"), ("乙", "two"), ("empty", ""), ("last", "end")] {
        assert_eq!(
            fs::read_to_string(dest.join("bundle").join(name)).unwrap(),
            value
        );
    }
    let again = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
    assert_ne!(again.paths, plan.paths);
    assert_eq!(fs::read(dest.join(&again.paths[2])).unwrap(), b"two");
}

#[test]
fn limits_cancellation_and_corrupt_skipped_data_leave_no_output() {
    let tmp = sandbox();
    let path = tmp.path().join("bundle.7z");
    let dest = tmp.path().join("out");
    solid(&path, true);
    for dry_run in [true, false] {
        for (max_entries, max_bytes) in [(5, 17), (6, 16)] {
            let options = ExtractOptions {
                dry_run,
                max_entries,
                max_bytes,
                ..Default::default()
            };
            assert!(extract_archive(&path, &dest, &options, |_, _| true).is_err());
            assert!(!dest.exists());
        }
    }
    let options = ExtractOptions {
        max_entries: 6,
        max_bytes: 17,
        ..Default::default()
    };
    for stop in [0, 3, 9] {
        let err = extract_archive(&path, &dest, &options, |done, _| done != stop).unwrap_err();
        assert!(err.to_string().contains("取消"));
        assert!(!dest.exists());
    }
    let mut bytes = fs::read(&path).unwrap();
    let i = bytes.windows(8).position(|s| s == b"metadata").unwrap();
    bytes[i] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(list_archive(&path, None).is_ok());
    assert!(extract_archive(&path, &dest, &options, |_, _| true).is_err());
    assert!(!dest.exists());
}

#[test]
fn independent_encrypted_metadata_block_does_not_require_password() {
    let tmp = sandbox();
    let path = tmp.path().join("metadata.7z");
    let dest = tmp.path().join("out");
    let mut writer = ArchiveWriter::create(&path).unwrap();
    writer.set_content_methods(vec![
        AesEncoderOptions::new("密碼".into()).into(),
        EncoderMethod::COPY.into(),
    ]);
    writer.set_encrypt_header(false);
    writer
        .push_archive_entry(
            ArchiveEntry::new_file("__MACOSX/meta"),
            Some(&b"hidden"[..]),
        )
        .unwrap();
    writer.set_content_methods(vec![EncoderMethod::COPY.into()]);
    writer
        .push_archive_entry(ArchiveEntry::new_file("visible"), Some(&b"ok"[..]))
        .unwrap();
    writer.finish().unwrap();
    let plan = extract_archive(
        &path,
        &dest,
        &ExtractOptions {
            dry_run: true,
            ..Default::default()
        },
        |_, _| true,
    )
    .unwrap();
    assert_eq!((plan.skipped, plan.encrypted, plan.paths.len()), (1, 0, 1));
    let options = ExtractOptions {
        max_bytes: 2,
        ..Default::default()
    };
    let actual = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
    assert_eq!(plan, actual);
    assert_eq!(fs::read(dest.join("visible")).unwrap(), b"ok");
    assert!(!dest.join("__MACOSX").exists());
}

#[test]
fn filtered_blocks_do_not_hide_empty_outputs_or_consume_budget() {
    let tmp = sandbox();
    let path = tmp.path().join("filtered.7z");
    let dest = tmp.path().join("out");
    for keep_empty in [false, true] {
        let mut writer = ArchiveWriter::create(&path).unwrap();
        writer.set_content_methods(vec![EncoderMethod::COPY.into()]);
        writer
            .push_archive_entry(ArchiveEntry::new_file("__MACOSX/data"), Some(&b"skip"[..]))
            .unwrap();
        if keep_empty {
            writer
                .push_archive_entry(ArchiveEntry::new_file("empty"), None::<&[u8]>)
                .unwrap();
        }
        writer.finish().unwrap();
        let options = ExtractOptions {
            max_bytes: 0,
            ..Default::default()
        };
        let plan = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
        assert_eq!(plan.skipped, 1);
        assert_eq!(dest.exists(), keep_empty);
        if keep_empty {
            assert_eq!(fs::metadata(dest.join("empty")).unwrap().len(), 0);
        }
    }
}

#[test]
fn malformed_solid_metadata_blocks_extraction() {
    let tmp = sandbox();
    let path = tmp.path().join("solid.7z");
    let dest = tmp.path().join("out");
    solid(&path, true);
    let mut bytes = fs::read(&path).unwrap();
    let i = bytes.windows(8).position(|s| s == b"metadata").unwrap();
    bytes[i] ^= 0xff;
    fs::write(&path, bytes).unwrap();
    assert!(extract_archive(&path, &dest, &ExtractOptions::default(), |_, _| true).is_err());
    assert!(!dest.exists());
}

#[test]
fn encrypted_content_and_headers() {
    for header in [false, true] {
        let tmp = sandbox();
        let path = tmp.path().join("encrypted.7z");
        let dest = tmp.path().join("out");
        let mut writer = ArchiveWriter::create(&path).unwrap();
        writer.set_content_methods(vec![
            AesEncoderOptions::new("密码".into()).into(),
            EncoderMethod::LZMA2.into(),
        ]);
        writer.set_encrypt_header(header);
        writer
            .push_archive_entry(ArchiveEntry::new_file("payload"), Some(&b"secret"[..]))
            .unwrap();
        writer.finish().unwrap();
        assert_eq!(list_archive(&path, None).is_err(), header);
        let mut options = ExtractOptions {
            dry_run: true,
            ..Default::default()
        };
        assert_eq!(
            extract_archive(&path, &dest, &options, |_, _| true).is_err(),
            header
        );
        options.dry_run = false;
        for password in [None, Some(&b"wrong"[..]), Some(&b"\xff"[..])] {
            options.password = password;
            assert!(extract_archive(&path, &dest, &options, |_, _| true).is_err());
            assert!(!dest.exists());
        }
        options.password = Some("密码".as_bytes());
        let plan = extract_archive(&path, &dest, &options, |_, _| true).unwrap();
        assert_eq!(plan.encrypted, 1);
        assert_eq!(fs::read(dest.join("payload")).unwrap(), b"secret");
    }
}

#[test]
fn rejects_dangerous_attributes_paths_and_duplicates() {
    let tmp = sandbox();
    let path = tmp.path().join("unsafe.7z");
    let dest = tmp.path().join("out");
    for (name, attributes) in [
        ("../bad", 0),
        ("__MACOSX/link", 0x400),
        ("device", 0x40),
        ("link", 0o120777 << 16),
        ("fifo", 0o010644 << 16),
        ("file", 0),
        ("file/sub", 0),
    ] {
        let mut writer = ArchiveWriter::create(&path).unwrap();
        writer
            .push_archive_entry(ArchiveEntry::new_file("file"), None::<&[u8]>)
            .unwrap();
        let mut entry = ArchiveEntry::new_file(name);
        entry.has_windows_attributes = true;
        entry.windows_attributes = attributes;
        writer.push_archive_entry(entry, None::<&[u8]>).unwrap();
        writer.finish().unwrap();
        assert!(
            extract_archive(&path, &dest, &ExtractOptions::default(), |_, _| true).is_err(),
            "{name}"
        );
        assert!(!dest.exists());
    }
}

#[test]
fn self_extracting_zip_and_unknown_magic() {
    let tmp = sandbox();
    let path = tmp.path().join("wrong.7z");
    let dest = tmp.path().join("out");
    fs::write(&path, b"MZstub").unwrap();
    assert!(detect_format(&path).is_err());
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer
        .start_file("a", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"abc").unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(&writer.finish().unwrap().into_inner())
        .unwrap();
    assert_eq!(detect_format(&path).unwrap(), ArchiveFormat::Zip);
    assert_eq!(list_archive(&path, None).unwrap().names, ["a"]);
    extract_archive(&path, &dest, &ExtractOptions::default(), |_, _| true).unwrap();
    assert_eq!(fs::read(dest.join("a")).unwrap(), b"abc");
}
