use std::io::Cursor;
use zip::{ZipWriter, write::SimpleFileOptions};
use zip_names::list_names;

fn archive(entries: &[(&[u8], bool)]) -> Cursor<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (index, (name, _)) in entries.iter().enumerate() {
        writer
            .start_file(
                format!("{index:0width$}", width = name.len()),
                SimpleFileOptions::default(),
            )
            .unwrap();
    }
    let mut bytes = writer.finish().unwrap().into_inner();
    let records: Vec<_> = bytes
        .windows(4)
        .enumerate()
        .filter_map(|(i, sig)| (sig == b"PK\x01\x02").then_some(i))
        .collect();
    // Leave local headers unchanged to test central directory precedence.
    for (pos, &(name, utf8)) in records.into_iter().zip(entries) {
        bytes[pos + 46..pos + 46 + name.len()].copy_from_slice(name);
        if utf8 {
            bytes[pos + 9] |= 0x08;
        }
    }
    Cursor::new(bytes)
}

#[test]
fn detects_gbk_across_unmarked_names_only() {
    let (gbk, _, _) = encoding_rs::GBK.encode("中文文件名测试报告.txt");
    let listing = list_names(archive(&[
        (&gbk, false),
        ("中文目录/你好.txt".as_bytes(), true),
        (b"\xc2\xa9.txt", false),
        (b"a.txt", false),
    ]))
    .unwrap();
    assert_eq!(listing.encoding, "GBK");
    assert_eq!(
        listing.names,
        [
            "中文文件名测试报告.txt",
            "中文目录/你好.txt",
            "漏.txt",
            "a.txt"
        ]
    );
}

#[test]
fn preserves_duplicates_in_order() {
    let listing = list_names(archive(&[(b"z", false), (b"a", false), (b"z", false)])).unwrap();
    assert_eq!(listing.names, ["z", "a", "z"]);
}

#[test]
fn utf8_when_no_unmarked_names() {
    let listing = list_names(archive(&[("中文.txt".as_bytes(), true)])).unwrap();
    assert_eq!(listing.encoding, "UTF-8");
    assert_eq!(listing.names, ["中文.txt"]);
    assert!(list_names(archive(&[])).unwrap().names.is_empty());
}
