use super::*;
use std::{fs, io::Write, os::unix::fs::symlink};
use zip::{ZipWriter, write::SimpleFileOptions};

fn sandbox() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

fn archive(dir: &Path, names: &[&str]) -> PathBuf {
    let path = dir.join("bundle.zip");
    let mut writer = ZipWriter::new(File::create(&path).unwrap());
    for (index, name) in names.iter().enumerate() {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        if name.ends_with('/') {
            writer.add_directory(*name, options).unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            write!(writer, "value-{index}").unwrap();
        }
    }
    writer.finish().unwrap();
    path
}

fn encrypted_archive(
    dir: &Path,
    method: CompressionMethod,
    aes: Option<zip::AesMode>,
    data: &[u8],
) -> PathBuf {
    use zip::unstable::write::FileOptionsExt;
    let path = dir.join("encrypted.zip");
    let mut writer = ZipWriter::new(File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(method);
    let opts = match aes {
        Some(mode) => opts.with_aes_encryption(mode, "test-password"),
        None => opts.with_deprecated_encryption(b"test-password").unwrap(),
    };
    writer.start_file("payload", opts).unwrap();
    writer.write_all(data).unwrap();
    writer.finish().unwrap();
    path
}

#[test]
fn encrypted_preview_password_and_extraction() {
    for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
        for aes in [Some(zip::AesMode::Aes256), Some(zip::AesMode::Aes128), None] {
            let temp = sandbox();
            let zip = encrypted_archive(temp.path(), method, aes, b"contents");
            let dest = temp.path().join("out");
            let plan = extract_zip(&zip, &dest, None, true).unwrap();
            assert_eq!((plan.encrypted, plan.total_bytes), (1, 8));
            assert!(!dest.exists());
            let missing = extract_zip(&zip, &dest, None, false).unwrap_err();
            assert!(missing.to_string().contains("--password-stdin"));
            let mut options = ExtractOptions {
                password: Some(b"wrong-secret"),
                ..Default::default()
            };
            let err = extract_with_options(&zip, &dest, &options, |_, _| true).unwrap_err();
            assert!(err.to_string().contains("密码"));
            assert!(!format!("{err:?}").contains("wrong-secret"));
            assert!(!dest.exists());
            options.password = Some(b"test-password");
            assert_eq!(
                extract_with_options(&zip, &dest, &options, |_, _| true).unwrap(),
                plan
            );
            assert_eq!(fs::read(dest.join("payload")).unwrap(), b"contents");
        }
    }
}

#[test]
fn encrypted_preview_rejects_invalid_headers_and_lengths() {
    let temp = sandbox();
    let zip = encrypted_archive(
        temp.path(),
        CompressionMethod::Stored,
        Some(zip::AesMode::Aes256),
        b"contents",
    );
    let original = fs::read(&zip).unwrap();
    let central = original
        .windows(4)
        .rposition(|b| b == b"PK\x01\x02")
        .unwrap();
    let dest = temp.path().join("out");
    // Invalid local signature, oversized local extra field, insufficient AES
    // framing, and a Stored payload shorter than the declared plaintext.
    for (offset, value) in [(0, 0), (28, 255), (central + 20, 27), (central + 20, 35)] {
        let mut bytes = original.clone();
        bytes[offset] = value;
        fs::write(&zip, bytes).unwrap();
        assert!(
            extract_zip(&zip, &dest, None, true).is_err(),
            "offset {offset}, value {value}"
        );
        assert!(!dest.exists());
    }
}

#[test]
fn aes_authentication_failure_rolls_back_even_empty_files() {
    for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
        let temp = sandbox();
        let zip = encrypted_archive(temp.path(), method, Some(zip::AesMode::Aes192), b"");
        let dest = temp.path().join("out");
        let options = ExtractOptions {
            password: Some(b"test-password"),
            ..Default::default()
        };
        extract_with_options(&zip, temp.path(), &options, |_, _| true).unwrap();
        let mut bytes = fs::read(&zip).unwrap();
        let central = bytes.windows(4).rposition(|b| b == b"PK\x01\x02").unwrap();
        bytes[central - 1] ^= 1;
        fs::write(&zip, bytes).unwrap();
        assert!(extract_with_options(&zip, &dest, &options, |_, _| true).is_err());
        assert!(!dest.exists());
    }
}

#[test]
fn cancellation_during_planning_copy_and_before_publish() {
    let temp = sandbox();
    let data = vec![42; 200_000];
    let zip = encrypted_archive(
        temp.path(),
        CompressionMethod::Deflated,
        Some(zip::AesMode::Aes256),
        &data,
    );
    let dest = temp.path().join("out/sub");
    let options = ExtractOptions {
        password: Some(b"test-password"),
        ..Default::default()
    };
    for phase in 0..3 {
        let mut previous = 0;
        let mut complete = 0;
        let err = extract_with_options(&zip, &dest, &options, |done, total| {
            assert!(previous <= done && done <= total);
            previous = done;
            if total == 0 {
                return phase != 0;
            }
            assert_eq!(total, data.len() as u64);
            if phase == 1 && done > 0 {
                assert!(done < total);
                return false;
            }
            if done == total {
                complete += 1;
            }
            complete < 2
        })
        .unwrap_err();
        assert!(err.to_string().contains("取消"));
        assert!(!temp.path().join("out").exists());
    }
}

#[test]
fn entry_and_byte_limits_apply_before_publication() {
    let temp = sandbox();
    let zip = archive(temp.path(), &["a", "b", "._skip"]);
    let dest = temp.path().join("out");
    let mut options = ExtractOptions::default();
    assert_eq!((options.max_bytes, options.max_entries), (8 << 30, 100_000));
    for dry_run in [true, false] {
        options.dry_run = dry_run;
        for (entries, bytes) in [(2, 14), (3, 13)] {
            options.max_entries = entries;
            options.max_bytes = bytes;
            assert!(extract_with_options(&zip, &dest, &options, |_, _| true).is_err());
            assert!(!dest.exists());
        }
        options.max_bytes = 14;
        extract_with_options(&zip, &dest, &options, |_, _| true).unwrap();
    }
}

#[test]
fn planning_preserves_order_and_skips_metadata() {
    let temp = sandbox();
    let zip = archive(
        temp.path(),
        &["b", "._skip", "a/", "a/.DS_Store", "__MACOSX/c", "d"],
    );
    let dest = temp.path().join("missing/sub");
    let plan = extract_zip(&zip, &dest, None, true).unwrap();
    assert!(!dest.exists());
    assert_eq!(
        plan.paths,
        ["bundle/b", "bundle/a", "bundle/d"].map(PathBuf::from)
    );
    assert_eq!((plan.skipped, plan.total_bytes), (3, 14));
    assert_eq!(plan, extract_zip(&zip, &dest, None, false).unwrap());
    assert!(dest.join("bundle/a").is_dir());
    assert_eq!(fs::read(dest.join("bundle/d")).unwrap(), b"value-5");
}

#[test]
fn retained_metadata_is_selectable_and_counts_toward_limits() {
    let temp = sandbox();
    let zip = archive(temp.path(), &["._a", "__MACOSX/b", "c/.DS_Store"]);
    let dest = temp.path().join("out");
    let mut options = ExtractOptions {
        filter_metadata: false,
        dry_run: true,
        ..Default::default()
    };
    let run = |opts: &ExtractOptions| extract_archive(&zip, &dest, opts, |_, _| true);
    let plan = run(&options).unwrap();
    assert_eq!((plan.skipped, plan.total_bytes), (0, 21));
    assert_eq!(
        plan.paths,
        ["bundle/._a", "bundle/__MACOSX/b", "bundle/c/.DS_Store"].map(PathBuf::from)
    );
    options.selected_paths = Some(vec![plan.paths[1].clone()]);
    options.dry_run = false;
    options.max_bytes = 20;
    assert!(run(&options).is_err());
    assert!(!dest.exists());
    options.max_bytes = 21;
    assert_eq!(run(&options).unwrap().total_bytes, 7);
    assert_eq!(fs::read(dest.join(&plan.paths[1])).unwrap(), b"value-1");
    assert!(!dest.join(&plan.paths[0]).exists());
}

#[test]
fn metadata_paths_and_links_are_checked_with_either_setting() {
    let temp = sandbox();
    let dest = temp.path().join("out");
    for link in [false, true] {
        let zip = if link {
            let path = temp.path().join("link.zip");
            let mut writer = ZipWriter::new(File::create(&path).unwrap());
            writer
                .add_symlink("._link", "outside", SimpleFileOptions::default())
                .unwrap();
            writer.finish().unwrap();
            path
        } else {
            archive(temp.path(), &["__MACOSX/../outside"])
        };
        for filter_metadata in [false, true] {
            let options = ExtractOptions {
                filter_metadata,
                ..Default::default()
            };
            assert!(extract_archive(&zip, &dest, &options, |_, _| true).is_err());
            assert!(!dest.exists());
        }
    }
}

#[test]
fn same_raw_names_with_distinct_unicode_paths() {
    let temp = sandbox();
    let zip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/duplicates.zip");
    let plan = extract_zip(&zip, temp.path(), None, false).unwrap();
    assert_eq!(
        plan.paths,
        ["duplicates/甲", "duplicates/乙"].map(PathBuf::from)
    );
    assert!(plan.paths.iter().all(|p| temp.path().join(p).is_file()));
}

#[test]
fn invalid_names_and_boundaries() {
    for name in [
        "", "../x", "/a", "a//b", "a/./b", "a/..", "a\\..\\b", "C:x", "a\0b", "x\n", "x\u{85}",
        "x�",
    ] {
        assert!(checked_path(name).is_err(), "{name:?}");
    }
    assert!(checked_path(&"a".repeat(255)).is_ok());
    assert!(checked_path(&"a".repeat(256)).is_err());
    assert!(checked_path(&"a/".repeat(128)).is_ok());
    assert!(checked_path(&"a/".repeat(129)).is_err());
    let temp = sandbox();
    let zip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/gbk.zip");
    for dry in [true, false] {
        assert!(extract_zip(&zip, temp.path(), Some("utf-8"), dry).is_err());
    }
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn no_follow_and_no_replace_even_after_planning() {
    let temp = sandbox();
    let dir = temp.path();
    let zip = archive(dir, &["file.txt"]);
    symlink("missing", dir.join("file.txt")).unwrap();
    let plan = extract_zip(&zip, dir, None, true).unwrap();
    assert_eq!(plan.paths, [PathBuf::from("file (1).txt")]);
    assert_eq!(plan, extract_zip(&zip, dir, None, false).unwrap());
    assert!(!dir.join("missing").exists());
    symlink(dir, dir.join("link")).unwrap();
    for dry in [true, false] {
        assert!(extract_zip(&zip, &dir.join("link/out"), None, dry).is_err());
        assert!(extract_zip(&zip, &dir.join("missing/../link"), None, dry).is_err());
    }
    let parent = File::open(dir).unwrap();
    let mut stage = output::Stage::new(&parent).unwrap();
    let path = Path::new("race");
    stage.file(path, false).unwrap();
    fs::write(dir.join(path), b"existing").unwrap();
    assert!(stage.publish(path).is_err());
    assert_eq!(fs::read(dir.join(path)).unwrap(), b"existing");
}

#[test]
fn corrupt_second_entry_rolls_back_staging_and_new_parents() {
    for field in [16, 24] {
        let temp = sandbox();
        let zip = archive(temp.path(), &["tree/a", "tree/b"]);
        let mut bytes = fs::read(&zip).unwrap();
        let last = bytes.windows(4).rposition(|b| b == b"PK\x01\x02").unwrap();
        bytes[last + field] ^= 1;
        fs::write(&zip, bytes).unwrap();
        let dest = temp.path().join("out/sub");
        assert!(extract_zip(&zip, &dest, None, false).is_err());
        assert!(!temp.path().join("out").exists());
    }
}

#[test]
fn macos_app_bundle_preserves_extension_wraps_contents_restores_exec_and_safe_symlinks() {
    use std::os::unix::fs::PermissionsExt;

    let temp = sandbox();
    let dir = temp.path();

    // 1. Archive named `Demo.app.zip` packed from inside `Demo.app` (only `Contents/...`),
    //    containing an executable binary (with dangerous SUID bit that must be stripped),
    //    a regular plist, and a safe Framework relative symlink `Versions/Current -> A`.
    let app_zip = dir.join("Demo.app.zip");
    {
        let mut w = ZipWriter::new(File::create(&app_zip).unwrap());
        let exec_opts = SimpleFileOptions::default().unix_permissions(0o6777);
        w.start_file("Contents/MacOS/demo", exec_opts).unwrap();
        w.write_all(b"#!/bin/sh\necho ok\n").unwrap();
        let plist_opts = SimpleFileOptions::default().unix_permissions(0o644);
        w.start_file("Contents/Info.plist", plist_opts).unwrap();
        w.write_all(b"<plist/>").unwrap();
        w.start_file(
            "Contents/Frameworks/Foo.framework/Versions/A/Foo",
            plist_opts,
        )
        .unwrap();
        w.write_all(b"lib").unwrap();
        w.add_symlink(
            "Contents/Frameworks/Foo.framework/Versions/Current",
            "A",
            SimpleFileOptions::default(),
        )
        .unwrap();
        w.finish().unwrap();
    }

    let out = dir.join("apps");
    let first = extract_zip(&app_zip, &out, None, false).unwrap();
    assert!(
        first
            .paths
            .iter()
            .all(|p| p.starts_with(Path::new("Demo.app/Contents"))),
        "bare Contents/ should be wrapped in Demo.app: {:?}",
        first.paths
    );
    assert!(out.join("Demo.app/Contents/Info.plist").is_file());
    let bin_mode = fs::metadata(out.join("Demo.app/Contents/MacOS/demo"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(bin_mode & 0o100, 0, "executable bit should be restored");
    assert_eq!(
        bin_mode & 0o7077,
        0,
        "SUID/SGID/group/world bits must be stripped"
    );
    let plist_mode = fs::metadata(out.join("Demo.app/Contents/Info.plist"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(
        plist_mode & 0o111,
        0,
        "regular file should not be executable"
    );
    let link_target =
        fs::read_link(out.join("Demo.app/Contents/Frameworks/Foo.framework/Versions/Current"))
            .unwrap();
    assert_eq!(link_target, PathBuf::from("A"));

    // 2. Re-extracting into the same directory numbers before `.app` (`Demo (1).app`),
    //    never `Demo.app (1)` which Finder would treat as a plain folder.
    let second = extract_zip(&app_zip, &out, None, false).unwrap();
    assert!(
        second
            .paths
            .iter()
            .all(|p| p.starts_with(Path::new("Demo (1).app/Contents"))),
        "collision must preserve .app extension: {:?}",
        second.paths
    );
    assert!(out.join("Demo (1).app/Contents/Info.plist").is_file());
    assert!(!out.join("Demo.app (1)").exists());
}

#[test]
fn escaping_and_absolute_symlinks_are_rejected_in_zip_and_tar() {
    for bad_target in ["../../outside", "/etc/passwd"] {
        let temp = sandbox();
        let dir = temp.path();

        // ZIP
        let zip_path = dir.join("evil.zip");
        let mut w = ZipWriter::new(File::create(&zip_path).unwrap());
        w.start_file("App.app/Contents/Info.plist", SimpleFileOptions::default())
            .unwrap();
        w.write_all(b"ok").unwrap();
        w.add_symlink(
            "App.app/Contents/bad",
            bad_target,
            SimpleFileOptions::default(),
        )
        .unwrap();
        w.finish().unwrap();

        let out = dir.join("out_zip");
        for dry in [true, false] {
            assert!(
                extract_zip(&zip_path, &out, None, dry).is_err(),
                "zip should reject {bad_target} (dry={dry})"
            );
            assert!(!out.exists());
        }

        // TAR
        let tar_path = dir.join("evil.tar");
        let mut tb = tar::Builder::new(File::create(&tar_path).unwrap());
        let mut h = tar::Header::new_gnu();
        h.set_size(2);
        h.set_mode(0o644);
        h.set_cksum();
        tb.append_data(&mut h, "App.app/Contents/Info.plist", &b"ok"[..])
            .unwrap();
        let mut lh = tar::Header::new_gnu();
        lh.set_entry_type(tar::EntryType::Symlink);
        lh.set_size(0);
        lh.set_mode(0o777);
        lh.set_cksum();
        tb.append_link(&mut lh, "App.app/Contents/bad", bad_target)
            .unwrap();
        tb.finish().unwrap();

        let out_tar = dir.join("out_tar");
        for dry in [true, false] {
            let opts = ExtractOptions {
                dry_run: dry,
                ..Default::default()
            };
            assert!(
                extract_archive(&tar_path, &out_tar, &opts, |_, _| true).is_err(),
                "tar should reject {bad_target} (dry={dry})"
            );
            assert!(!out_tar.exists());
        }
    }
}

#[test]
fn split_001_zip_and_7z_and_sfx_rar5_extract_cleanly() {
    let temp = sandbox();
    let dir = temp.path();

    // 1. Split `.zip.001` + `.zip.002` + `.zip.003` opened from `.002`
    let full_zip = archive(dir, &["分卷/a.txt", "分卷/b.txt"]);
    let zip_bytes = fs::read(&full_zip).unwrap();
    let chunk = (zip_bytes.len() / 3).max(1);
    let mut parts = Vec::new();
    for (idx, slice) in zip_bytes.chunks(chunk).enumerate() {
        let p = dir.join(format!("bundle.zip.{:03}", idx + 1));
        fs::write(&p, slice).unwrap();
        parts.push(p);
    }
    let out_zip = dir.join("out_zip");
    let plan =
        extract_archive(&parts[1], &out_zip, &ExtractOptions::default(), |_, _| true).unwrap();
    assert_eq!(plan.volumes, parts.len());
    assert_eq!(
        plan.paths,
        [PathBuf::from("分卷/a.txt"), PathBuf::from("分卷/b.txt")]
    );
    assert!(out_zip.join("分卷/a.txt").is_file());
    assert!(out_zip.join("分卷/b.txt").is_file());

    // 2. SFX RAR5 (PE `MZ` stub + RAR5 signature inside first 2 MiB)
    let sfx_rar = dir.join("game.part01.rar");
    let mut stub = vec![0u8; 4096];
    stub[..2].copy_from_slice(b"MZ");
    stub.extend_from_slice(b"Rar!\x1a\x07\x01\x00");
    fs::write(&sfx_rar, &stub).unwrap();
    assert_eq!(crate::detect_format(&sfx_rar).unwrap(), ArchiveFormat::Rar);
}
