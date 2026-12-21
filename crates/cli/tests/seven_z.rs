#![cfg(any(target_os = "linux", target_vendor = "apple"))]

use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader, encoder_options::Lzma2Options};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn sandbox() -> TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(base.canonicalize().unwrap()).unwrap()
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_zip-list"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn success(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn writer(path: &Path) -> ArchiveWriter<fs::File> {
    let mut writer = ArchiveWriter::create(path).unwrap();
    writer.set_content_methods(vec![Lzma2Options::from_level(0).into()]);
    writer
}

fn solid(path: &Path, names: &[&str]) {
    let mut archive = writer(path);
    let entries = names
        .iter()
        .map(|name| ArchiveEntry::new_file(name))
        .collect();
    let sources = (0..names.len())
        .map(|n| SourceReader::new(std::io::Cursor::new(vec![n as u8; 1234 + n])))
        .collect();
    archive.push_archive_entries(entries, sources).unwrap();
    archive.finish().unwrap();
}

#[test]
fn single_file_and_destination_symlink() {
    let tmp = sandbox();
    let dir = tmp.path();
    let mut w = writer(&dir.join("one.7z"));
    w.push_archive_entry(ArchiveEntry::new_file("资料.txt"), Some(&b"single"[..]))
        .unwrap();
    w.finish().unwrap();
    fs::create_dir(dir.join("real")).unwrap();
    std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
    assert!(
        !cli(dir, &["extract", "one.7z", "-d", "link/sub"])
            .status
            .success()
    );
    assert!(!dir.join("real/sub").exists());
    success(cli(dir, &["extract", "one.7z"]));
    assert_eq!(fs::read(dir.join("资料.txt")).unwrap(), b"single");
}

#[test]
fn link_attributes_are_not_regular_files() {
    let tmp = sandbox();
    let dir = tmp.path();
    for attributes in [0x400, (0o120777 << 16) | 0x8000] {
        let mut entry = ArchiveEntry::new_file("link");
        entry.has_windows_attributes = true;
        entry.windows_attributes = attributes;
        let mut w = writer(&dir.join("links.7z"));
        w.push_archive_entry(entry, Some(&b"other"[..])).unwrap();
        w.finish().unwrap();
        let result = cli(dir, &["extract", "links.7z"]);
        assert!(!result.status.success(), "{attributes:x}");
        assert!(!dir.join("link").exists());
    }
}

#[test]
fn encrypted_header_preview_and_extraction() {
    use sevenz_rust2::encoder_options::AesEncoderOptions;
    use std::{io::Write, process::Stdio};
    let temp = sandbox();
    let dir = temp.path();
    let pass = format!("测试{}", dir.file_name().unwrap().to_string_lossy());
    let mut w = writer(&dir.join("private.7z"));
    w.set_content_methods(vec![
        AesEncoderOptions::new(pass.as_str().into()).into(),
        Lzma2Options::from_level(0).into(),
    ]);
    w.set_encrypt_header(true);
    w.push_archive_entry(ArchiveEntry::new_file("文件.txt"), Some(&b"data"[..]))
        .unwrap();
    w.finish().unwrap();
    assert!(
        !cli(dir, &["extract", "private.7z", "--dry-run"])
            .status
            .success()
    );
    for preview in [true, false] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_zip-list"));
        command.current_dir(dir).args([
            "extract",
            "private.7z",
            "--password-stdin",
            "-d",
            "output",
        ]);
        if preview {
            command.arg("--dry-run");
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{pass}").unwrap();
        let result = success(child.wait_with_output().unwrap());
        assert!(result.contains("文件.txt") && !result.contains(&pass));
        assert_eq!(dir.join("output").exists(), !preview);
    }
    assert_eq!(fs::read(dir.join("output/文件.txt")).unwrap(), b"data");
}

#[test]
fn unknown_format_fails_without_creating_output() {
    let tmp = sandbox();
    let dir = tmp.path();
    fs::write(dir.join("unknown.7z"), b"plain text").unwrap();
    assert!(!cli(dir, &["unknown.7z"]).status.success());
    assert!(
        !cli(dir, &["extract", "unknown.7z", "-d", "out"])
            .status
            .success()
    );
    assert!(!dir.join("out").exists());
}

#[test]
fn solid_7z_skips_metadata_without_shifting_streams() {
    let temp = sandbox();
    let dir = temp.path();
    let path = dir.join("旅行.zip"); // Deliberately misleading extension.
    solid(&path, &["照片/杭州.jpg", "__MACOSX/ignored", "说明🌏.txt"]);
    let original = fs::read(&path).unwrap();
    let listing = success(cli(dir, &["旅行.zip"]));
    assert_eq!(listing, success(cli(dir, &["list", "旅行.zip"])));
    assert!(listing.contains("UTF-16LE") && listing.contains("说明🌏.txt"));
    let plan = success(cli(dir, &["extract", "旅行.zip", "--dry-run", "-d", "out"]));
    assert!(
        plan.contains("跳过 1") && plan.contains("2470 字节"),
        "{plan}"
    );
    assert!(!dir.join("out").exists());
    let result = cli(dir, &["extract", "旅行.zip", "--progress", "-d", "out"]);
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("100%"),
        "{result:?}"
    );
    let actual = success(result);
    assert!(plan.lines().skip(2).eq(actual.lines().skip(2)));
    assert_eq!(
        fs::read(dir.join("out/旅行/照片/杭州.jpg")).unwrap(),
        vec![0; 1234]
    );
    assert_eq!(
        fs::read(dir.join("out/旅行/说明🌏.txt")).unwrap(),
        vec![2; 1236]
    );
    assert!(!dir.join("out/旅行/__MACOSX").exists());
    assert_eq!(original, fs::read(path).unwrap());
}

#[test]
fn independent_blocks_and_empty_entries_preserve_one_root() {
    let temp = sandbox();
    let dir = temp.path();
    let mut w = writer(&dir.join("sample.7z"));
    w.push_archive_entry(ArchiveEntry::new_directory("项目"), None::<&[u8]>)
        .unwrap();
    w.push_archive_entry(ArchiveEntry::new_file("项目/a"), Some(&b"a"[..]))
        .unwrap();
    w.push_archive_entry(ArchiveEntry::new_directory("项目/空目录"), None::<&[u8]>)
        .unwrap();
    w.push_archive_entry(ArchiveEntry::new_file("项目/empty"), None::<&[u8]>)
        .unwrap();
    w.push_archive_entry(ArchiveEntry::new_file("项目/b"), Some(&b"bb"[..]))
        .unwrap();
    w.finish().unwrap();
    success(cli(dir, &["extract", "sample.7z"]));
    assert!(dir.join("项目/空目录").is_dir());
    assert_eq!(fs::metadata(dir.join("项目/empty")).unwrap().len(), 0);
    assert_eq!(fs::read(dir.join("项目/a")).unwrap(), b"a");
    assert_eq!(fs::read(dir.join("项目/b")).unwrap(), b"bb");
    fs::write(dir.join("项目/a"), b"old").unwrap();
    success(cli(dir, &["extract", "sample.7z"]));
    assert_eq!(fs::read(dir.join("项目/a")).unwrap(), b"old");
    assert_eq!(fs::read(dir.join("项目 (1)/a")).unwrap(), b"a");
}

#[test]
fn reject_unsafe_or_conflicting_7z_paths_before_writing() {
    let temp = sandbox();
    let dir = temp.path();
    for name in ["../escape", "..\\escape", "/absolute", "ok", "ok/child"] {
        solid(&dir.join("bad.7z"), &["ok", name]);
        for dry in [true, false] {
            let mut args = vec!["extract", "bad.7z", "-d", "out"];
            if dry {
                args.push("--dry-run");
            }
            let result = cli(dir, &args);
            assert!(
                !result.status.success() && !result.stderr.is_empty(),
                "{name}"
            );
            assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
        }
    }
}

#[test]
fn limits_and_damaged_stream_roll_back() {
    let temp = sandbox();
    let dir = temp.path();
    let path = dir.join("data.7z");
    solid(&path, &["a", "b"]);
    for (key, value) in [("--max-entries", "1"), ("--max-bytes", "2468")] {
        assert!(
            !cli(dir, &["extract", "data.7z", key, value, "-d", "out"])
                .status
                .success()
        );
        assert!(!dir.join("out").exists());
    }
    let mut data = fs::read(&path).unwrap();
    data[32] ^= 0xff; // Start of the first packed stream, after the signature header.
    fs::write(path, data).unwrap();
    assert!(
        !cli(dir, &["extract", "data.7z", "-d", "out"])
            .status
            .success()
    );
    assert!(!dir.join("out").exists());
}

#[test]
fn zip_with_7z_extension_still_uses_zip_decoder() {
    let temp = sandbox();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/short_gbk.zip");
    fs::copy(path, temp.path().join("short.7z")).unwrap();
    let listing = success(cli(temp.path(), &["short.7z"]));
    assert!(listing.contains("GBK") && listing.contains("图片.jpg"));
}
