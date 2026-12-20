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
    stage.file(path).unwrap();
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
