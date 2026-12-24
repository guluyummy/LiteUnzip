use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn sandbox() -> TempDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&root).unwrap();
    tempfile::tempdir_in(root.canonicalize().unwrap()).unwrap()
}

fn make(dir: &Path, names: &[&str]) {
    let mut writer = ZipWriter::new(fs::File::create(dir.join("示例.zip")).unwrap());
    for (i, name) in names.iter().enumerate() {
        let method = if i % 2 == 0 {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let opts = SimpleFileOptions::default().compression_method(method);
        if name.ends_with('/') {
            writer.add_directory(*name, opts).unwrap();
        } else if *name == "link" {
            writer.add_symlink("link", "../outside", opts).unwrap();
        } else {
            writer.start_file(*name, opts).unwrap();
            write!(writer, "payload-{i}").unwrap();
        }
    }
    writer.finish().unwrap();
}

#[test]
fn named_folder_wraps_single_entries_and_keeps_metadata_on_request() {
    for name in ["one", "other/sub", "示例", ".DS_Store"] {
        let tmp = sandbox();
        let dir = tmp.path();
        make(dir, &[name]);
        let args = ["extract", "示例.zip", "--named-folder", "--keep-metadata"];
        let preview = cli(dir, &[&args[..], &["--dry-run"]].concat());
        assert!(preview.status.success());
        let expected = format!("示例/{name}");
        assert!(
            String::from_utf8(preview.stdout)
                .unwrap()
                .contains(&expected)
        );
        assert!(!dir.join("示例").exists());
        assert!(cli(dir, &args).status.success());
        assert_eq!(fs::read(dir.join(expected)).unwrap(), b"payload-0");
    }
}

#[test]
fn named_folder_reuses_matching_roots_before_selection_and_numbering() {
    let tmp = sandbox();
    let dir = tmp.path();
    make(dir, &["示例/", "示例/示例/", "示例/示例/file", "other"]);
    fs::create_dir(dir.join("示例")).unwrap();
    fs::write(dir.join("示例 (1)"), b"original").unwrap();
    let args = ["extract", "示例.zip", "--named-folder"];
    let preview = cli(dir, &[&args[..], &["--dry-run"]].concat());
    assert!(preview.status.success());
    let output = String::from_utf8(preview.stdout).unwrap();
    assert!(output.contains("示例 (2)/file"));
    assert!(output.contains("示例 (2)/other"));
    assert!(!output.contains("示例 (2)/示例"));
    let selected = [&args[..], &["--select", "示例 (2)/file"]].concat();
    assert!(cli(dir, &selected).status.success());
    assert_eq!(fs::read(dir.join("示例 (2)/file")).unwrap(), b"payload-2");
    assert!(!dir.join("示例 (2)/other").exists());
    assert_eq!(fs::read_dir(dir.join("示例")).unwrap().count(), 0);
    assert_eq!(fs::read(dir.join("示例 (1)")).unwrap(), b"original");
}

#[test]
fn named_folder_rejects_collisions_before_selection() {
    for nested in ["示例/file", "示例/file/child"] {
        let tmp = sandbox();
        let dir = tmp.path();
        make(dir, &["file", nested]);
        let args = [
            "extract",
            "示例.zip",
            "--named-folder",
            "--select",
            "示例/file",
        ];
        assert!(
            !cli(dir, &[&args[..], &["--dry-run"]].concat())
                .status
                .success()
        );
        assert!(!cli(dir, &args).status.success());
        assert!(!dir.join("示例").exists());
    }
}

#[test]
fn select_uses_collapsed_preview_even_when_destination_exists() {
    let tmp = sandbox();
    let dir = tmp.path();
    make(
        dir,
        &["a/", "a/a/", "a/a/a/one", "a/a/a/two", "a/a/a/three"],
    );
    fs::create_dir(dir.join("a")).unwrap();
    let args = ["extract", "示例.zip", "--collapse-duplicate-dirs"];
    let result = cli(dir, &[&args[..], &["--dry-run"]].concat());
    assert!(result.status.success());
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(output.contains("a (1)/one"));
    assert!(!output.contains("a (1)/a/"));
    let selected = [
        &args[..],
        &["--select", "a (1)/two", "--select", "a (1)/three"],
    ]
    .concat();
    assert!(cli(dir, &selected).status.success());
    assert_eq!(fs::read(dir.join("a (1)/two")).unwrap(), b"payload-3");
    assert!(dir.join("a (1)/three").is_file());
    assert!(!dir.join("a (1)/one").exists());
    assert!(!cli(dir, &selected).status.success());
    assert!(!dir.join("a (2)").exists());
}

#[test]
fn limits_and_progress_are_independent_of_stdout() {
    let tmp = sandbox();
    let dir = tmp.path();
    make(dir, &["one", "two"]);
    for (key, value) in [
        ("--max-bytes", "17"),
        ("--max-entries", "1"),
        ("--max-bytes", "18446744073709551615GiB"),
    ] {
        for preview in [false, true] {
            let mut args = vec!["extract", "示例.zip", "-d", "out", key, value];
            if preview {
                args.push("--dry-run");
            }
            assert!(!cli(dir, &args).status.success());
            assert!(!dir.join("out").exists());
        }
    }
    let result = cli(
        dir,
        &[
            "extract",
            "示例.zip",
            "--max-entries",
            "2",
            "--max-bytes",
            "18B",
            "--progress",
        ],
    );
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("100%"));
    assert!(!String::from_utf8_lossy(&result.stdout).contains("进度"));
    let quiet = cli(
        dir,
        &[
            "extract",
            "示例.zip",
            "--no-progress",
            "--max-bytes",
            "1KiB",
        ],
    );
    assert!(quiet.status.success() && quiet.stderr.is_empty());
}

#[test]
fn encrypted_preview_and_password_stdin() {
    use std::process::Stdio;
    let tmp = sandbox();
    let dir = tmp.path();
    let pass = format!(" {} ", dir.file_name().unwrap().to_string_lossy());
    let mut writer = ZipWriter::new(fs::File::create(dir.join("encrypted.zip")).unwrap());
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .with_aes_encryption(zip::AesMode::Aes256, &pass);
    writer.start_file("加密.txt", opts).unwrap();
    writer.write_all(b"encrypted test data").unwrap();
    writer.finish().unwrap();
    let preview = ok(
        dir,
        &["extract", "encrypted.zip", "--dry-run", "--password"],
    );
    assert!(preview.contains("加密条目：1"));
    assert!(!cli(dir, &["extract", "encrypted.zip"]).status.success());
    for valid in [false, true] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_zip-list"))
            .current_dir(dir)
            .args(["extract", "encrypted.zip", "--password-stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = if valid {
            pass.clone()
        } else {
            format!("{pass}x")
        };
        writeln!(child.stdin.take().unwrap(), "{input}\r").unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.success(), valid);
        assert!(!String::from_utf8_lossy(&result.stderr).contains(&pass));
        assert!(!String::from_utf8_lossy(&result.stdout).contains(&pass));
        assert_eq!(dir.join("加密.txt").exists(), valid);
    }
    assert_eq!(
        fs::read(dir.join("加密.txt")).unwrap(),
        b"encrypted test data"
    );
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_zip-list"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = cli(dir, args);
    assert!(
        out.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn encoding_before_or_after_extract_has_the_same_effect() {
    let tmp = sandbox();
    let root = tmp.path();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/ambiguous_gbk.zip");
    fs::copy(src, root.join("sample.zip")).unwrap();
    let before = ok(
        root,
        &["--encoding", "gbk", "extract", "sample.zip", "--dry-run"],
    );
    let after = ok(
        root,
        &["extract", "sample.zip", "--encoding", "gbk", "--dry-run"],
    );
    assert_eq!(before, after);
    assert!(before.contains("漏.txt"));
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn empty_and_metadata_only_archives_create_nothing() {
    let tmp = sandbox();
    let root = tmp.path();
    for names in [&[][..], &["__MACOSX/a", ".DS_Store"][..]] {
        make(root, names);
        let result = ok(root, &["extract", "示例.zip", "-d", "output"]);
        assert!(result.contains("0 个条目"));
        assert!(!root.join("output").exists());
    }
}

#[test]
fn duplicate_names_do_not_silently_replace_each_other() {
    let tmp = sandbox();
    let root = tmp.path();
    make(root, &["first.txt", "other.txt"]);
    let path = root.join("示例.zip");
    let mut data = fs::read(&path).unwrap();
    while let Some(offset) = data.windows(9).position(|s| s == b"other.txt") {
        data[offset..offset + 9].copy_from_slice(b"first.txt");
    }
    fs::write(path, data).unwrap();
    assert_eq!(ok(root, &["示例.zip"]).matches("first.txt").count(), 2);
    assert!(!cli(root, &["extract", "示例.zip"]).status.success());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn explicit_root_and_child_are_extracted_once() {
    let tmp = sandbox();
    let root = tmp.path();
    make(root, &["project/", "project/data.txt", "project/empty/"]);
    ok(root, &["extract", "示例.zip", "--dir", "a/b"]);
    assert_eq!(
        fs::read(root.join("a/b/project/data.txt")).unwrap(),
        b"payload-1"
    );
    assert!(root.join("a/b/project/empty").is_dir());
}

#[test]
fn preview_matches_real_stored_and_deflated_files() {
    let tmp = sandbox();
    let root = tmp.path();
    make(
        root,
        &[
            "照片.jpg",
            "资料/说明.txt",
            "空目录/",
            "__MACOSX/junk",
            "._照片.jpg",
            "资料/.DS_Store",
        ],
    );
    let original = fs::read(root.join("示例.zip")).unwrap();
    let plan = ok(root, &["extract", "示例.zip", "--dry-run", "-d", "out"]);
    assert!(!root.join("out").exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    assert!(
        plan.contains("18 字节") && plan.contains("跳过 3"),
        "{plan}"
    );
    let result = ok(root, &["extract", "示例.zip", "-d", "out"]);
    assert_eq!(
        plan.lines().skip(2).collect::<Vec<_>>(),
        result.lines().skip(2).collect::<Vec<_>>()
    );
    let folder = root.join("out/示例");
    assert_eq!(fs::read(folder.join("照片.jpg")).unwrap(), b"payload-0");
    assert_eq!(
        fs::read(folder.join("资料/说明.txt")).unwrap(),
        b"payload-1"
    );
    assert!(folder.join("空目录").is_dir());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
    assert_eq!(fs::read_dir(folder.join("资料")).unwrap().count(), 1);
    assert_eq!(original, fs::read(root.join("示例.zip")).unwrap());
}

#[test]
fn one_root_and_existing_folder_are_never_merged() {
    let tmp = sandbox();
    let root = tmp.path();
    make(root, &["照片/a", "照片/b", ".DS_Store"]);
    ok(root, &["extract", "示例.zip"]);
    fs::write(root.join("照片/a"), b"original").unwrap();
    ok(root, &["extract", "示例.zip"]);
    assert_eq!(fs::read(root.join("照片/a")).unwrap(), b"original");
    assert_eq!(fs::read(root.join("照片 (1)/a")).unwrap(), b"payload-0");
    assert!(!root.join("示例").exists());
}

#[test]
fn list_and_single_file_keep_existing_content() {
    let tmp = sandbox();
    let root = tmp.path();
    make(root, &["file.txt"]);
    assert_eq!(ok(root, &["示例.zip"]), ok(root, &["list", "示例.zip"]));
    assert!(!root.join("file.txt").exists());
    fs::write(root.join("file.txt"), b"mine").unwrap();
    ok(root, &["extract", "示例.zip"]);
    assert_eq!(fs::read(root.join("file.txt")).unwrap(), b"mine");
    assert_eq!(fs::read(root.join("file (1).txt")).unwrap(), b"payload-0");
}

#[test]
fn decoded_names_drive_real_output() {
    let tmp = sandbox();
    let root = tmp.path();
    for (key, name) in [
        ("short_gbk", "图片.jpg"),
        ("central_only", "仅中央目录.txt"),
        ("ambiguous_gbk", "漏.txt"),
    ] {
        let src =
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/corpus/{key}.zip"));
        fs::copy(src, root.join("示例.zip")).unwrap();
        let mut args = vec!["extract", "示例.zip"];
        if key == "ambiguous_gbk" {
            args.extend(["--encoding", "gbk"]);
        }
        ok(root, &args);
        assert!(root.join(name).is_file(), "{key}");
    }
}

#[test]
fn unsafe_entries_rejected_before_writing() {
    for bad in [
        "../outside",
        "..\\outside",
        "/absolute",
        "C:\\escape",
        "link",
        "ok/file",
    ] {
        let tmp = sandbox();
        let root = tmp.path();
        make(root, &["ok", bad]);
        for dry in [true, false] {
            let mut args = vec!["extract", "示例.zip", "-d", "out"];
            if dry {
                args.push("--dry-run");
            }
            let output = cli(root, &args);
            assert!(!output.status.success(), "{bad:?}");
            assert_eq!(fs::read_dir(root).unwrap().count(), 1, "{bad:?}");
        }
    }
}

#[test]
fn failed_crc_leaves_no_partial_tree() {
    let tmp = sandbox();
    let root = tmp.path();
    make(root, &["one", "two", "three"]);
    let path = root.join("示例.zip");
    let mut data = fs::read(&path).unwrap();
    let pos = data.windows(9).position(|b| b == b"payload-2").unwrap();
    data[pos] ^= 1;
    fs::write(path, data).unwrap();
    assert!(!cli(root, &["extract", "示例.zip"]).status.success());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn destination_symlink_cannot_redirect_writes() {
    let tmp = sandbox();
    let root = tmp.path();
    make(root, &["file"]);
    fs::create_dir(root.join("outside")).unwrap();
    std::os::unix::fs::symlink("outside", root.join("redirect")).unwrap();
    assert!(
        !cli(root, &["extract", "示例.zip", "-d", "redirect/sub"])
            .status
            .success()
    );
    assert_eq!(fs::read_dir(root.join("outside")).unwrap().count(), 0);
}
