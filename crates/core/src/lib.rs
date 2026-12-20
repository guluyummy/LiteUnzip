use anyhow::{Context, Result};
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::UTF_8;
use std::io::{Read, Seek, SeekFrom};
use std::{fs::File, io::BufReader, path::Path};
use zip::{ExtraField, ZipArchive};

const UTF8_FLAG: u16 = 1 << 11;

pub struct Listing {
    pub encoding: &'static str,
    pub names: Vec<String>,
}

struct Entry {
    raw: Vec<u8>,
    utf8: bool,
}

pub fn list_zip(path: impl AsRef<Path>) -> Result<Listing> {
    let path = path.as_ref();
    let file = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
    list_names(BufReader::new(file))
        .with_context(|| format!("无法读取 ZIP 文件 {}", path.display()))
}

#[cfg(test)]
#[test]
fn gbk_to_utf8() {
    assert_eq!(
        decode_name(b"\xd6\xd0\xce\xc4.txt", encoding_rs::GBK),
        "中文.txt"
    );
}

fn decode_name(raw: &[u8], encoding: &'static encoding_rs::Encoding) -> String {
    encoding.decode_without_bom_handling(raw).0.into_owned()
}

pub fn list_names<R: Read + Seek>(reader: R) -> Result<Listing> {
    let entries = read_entries(ZipArchive::new(reader)?)?;
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    // Consecutive feeds form a single sample without copying all names again.
    for entry in entries.iter().filter(|entry| !entry.utf8) {
        detector.feed(&entry.raw, false);
    }
    detector.feed(&[], true);
    let detected = detector.guess(None, Utf8Detection::Allow);
    let names = entries
        .into_iter()
        .map(|entry| {
            let encoding = if entry.utf8 { UTF_8 } else { detected };
            decode_name(&entry.raw, encoding)
        })
        .collect();
    Ok(Listing {
        encoding: detected.name(),
        names,
    })
}

fn read_entries<R: Read + Seek>(mut archive: ZipArchive<R>) -> Result<Vec<Entry>> {
    let mut entries = Vec::with_capacity(archive.len());
    // zip coalesces duplicates and may replace both name and flags for Unicode Path.
    if !archive.has_duplicate_names() {
        for i in 0..archive.len() {
            let file = archive.by_index_raw(i)?;
            if file
                .extra_data_fields()
                .any(|f| matches!(f, ExtraField::UnicodePath(_)))
            {
                break;
            }
            entries.push(Entry {
                raw: file.name_raw().to_vec(),
                utf8: file.flags().as_u16() & UTF8_FLAG != 0,
            });
        }
        if entries.len() == archive.len() {
            return Ok(entries);
        }
    }
    entries.clear();
    let start = archive.central_directory_start();
    let mut reader = archive.into_inner();
    reader.seek(SeekFrom::Start(start))?;
    loop {
        let mut header = [0; 46];
        reader.read_exact(&mut header[..4])?;
        if &header[..4] != b"PK\x01\x02" {
            break;
        }
        reader.read_exact(&mut header[4..])?;
        let field = |offset: usize| u16::from_le_bytes([header[offset], header[offset + 1]]);
        let mut raw = vec![0; usize::from(field(28))];
        reader.read_exact(&mut raw)?;
        entries.push(Entry {
            raw,
            utf8: field(8) & UTF8_FLAG != 0,
        });
        let extra_and_comment = i64::from(field(30)) + i64::from(field(32));
        reader.seek_relative(extra_and_comment)?;
    }
    Ok(entries)
}
