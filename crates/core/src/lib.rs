mod extract;
mod scoring;

pub use extract::{
    ExtractOptions, ExtractionPlan, extract_archive, extract_with_options, extract_zip,
};

use anyhow::{Context, Result, ensure};
use encoding_rs::{Encoding, UTF_8};
use std::io::{Read, Seek};
use std::{fs::File, io::BufReader, path::Path};
use zip::{ExtraField, ZipArchive, unstable::read::ZipIterable};

const UTF8_FLAG: u16 = 1 << 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    Rar,
    Tar,
    Gz,
    Xz,
    Bz2,
    TarGz,
    TarXz,
    TarBz2,
}

/// A 7z or RAR index cannot be listed or previewed without a password.
#[derive(Debug)]
pub struct HeaderPasswordRequired;

impl std::fmt::Display for HeaderPasswordRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("加密文件头需要密码，请使用 --password 或 --password-stdin")
    }
}
impl std::error::Error for HeaderPasswordRequired {}

fn identify(path: &Path, reader: &mut BufReader<File>) -> Result<ArchiveFormat> {
    use std::io::BufRead;
    let prefix = reader.fill_buf()?;
    if prefix.starts_with(b"7z\xbc\xaf\x27\x1c") {
        return Ok(ArchiveFormat::SevenZ);
    }
    if prefix.starts_with(b"Rar!\x1a\x07\x00") || prefix.starts_with(b"Rar!\x1a\x07\x01\x00") {
        return Ok(ArchiveFormat::Rar);
    }
    if matches!(
        prefix.get(..4),
        Some(b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08" | b"PK\x06\x06")
    ) {
        return Ok(ArchiveFormat::Zip);
    }
    if let Some(format) = extract::streams::detect(path, reader)? {
        return Ok(format);
    }
    // Self-extracting ZIPs may have arbitrary bytes before the first local header.
    ZipIterable::try_new(&mut *reader, Default::default()).context("无法识别的压缩格式")?;
    reader.rewind()?;
    Ok(ArchiveFormat::Zip)
}

pub fn detect_format(path: &Path) -> Result<ArchiveFormat> {
    identify(path, &mut BufReader::new(File::open(path)?))
}

pub fn list_archive(path: &Path, encoding: Option<&str>) -> Result<Listing> {
    let mut reader = BufReader::with_capacity(256 * 1024, File::open(path)?);
    match identify(path, &mut reader)? {
        ArchiveFormat::Zip => list_names_with_encoding(reader, encoding),
        ArchiveFormat::SevenZ => extract::list_seven(&mut reader, encoding),
        ArchiveFormat::Rar => extract::list_rar(path, encoding),
        format => extract::streams::list(path, &mut reader, format, encoding),
    }
}

#[derive(Debug)]
pub struct Listing {
    /// Canonical encoding used for names without a UTF-8 declaration.
    pub encoding: &'static str,
    /// Winner first, followed by close alternatives. Empty for a clear or manual choice.
    pub ambiguous: Vec<&'static str>,
    pub names: Vec<String>,
}

struct Entry {
    raw: Vec<u8>,
    utf8: bool,
}

pub fn list_zip(path: impl AsRef<Path>) -> Result<Listing> {
    list_zip_with_encoding(path, None)
}

pub fn list_zip_with_encoding(path: impl AsRef<Path>, encoding: Option<&str>) -> Result<Listing> {
    let path = path.as_ref();
    let file = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
    list_names_with_encoding(BufReader::new(file), encoding)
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

fn decode_name(raw: &[u8], encoding: &'static Encoding) -> String {
    encoding.decode_without_bom_handling(raw).0.into_owned()
}

pub fn list_names<R: Read + Seek>(reader: R) -> Result<Listing> {
    list_names_with_encoding(reader, None)
}

/// Use an encoding_rs label or detect one encoding across all undeclared names.
/// The UTF-8 flag takes precedence over a valid central-directory Unicode Path.
pub fn list_names_with_encoding<R: Read + Seek>(
    reader: R,
    encoding: Option<&str>,
) -> Result<Listing> {
    let manual = encoding
        .map(|label| {
            Encoding::for_label_no_replacement(label.as_bytes())
                .with_context(|| format!("未知或不支持的编码标签 (--encoding)：{label:?}"))
        })
        .transpose()?;
    let entries = read_entries(reader)?;
    let (fallback, ambiguous) = match manual {
        Some(encoding) => (encoding, Vec::new()),
        None => scoring::detect(entries.iter().filter(|e| !e.utf8).map(|e| e.raw.as_slice())),
    };
    let names = entries
        .into_iter()
        .map(|entry| {
            let encoding = if entry.utf8 { UTF_8 } else { fallback };
            decode_name(&entry.raw, encoding)
        })
        .collect();
    Ok(Listing {
        encoding: fallback.name(),
        ambiguous,
        names,
    })
}

fn read_entries<R: Read + Seek>(mut reader: R) -> Result<Vec<Entry>> {
    // zip coalesces duplicates and may replace both name and flags for Unicode Path.
    if let Ok(mut archive) = ZipArchive::new(&mut reader)
        && !archive.has_duplicate_names()
    {
        let mut entries = Vec::with_capacity(archive.len());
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
    read_directory(reader)
}

fn read_directory<R: Read + Seek>(reader: R) -> Result<Vec<Entry>> {
    // A short 0x7075 can fail ZipArchive::new. ZipIterable locates the directory
    // (including ZIP64) and files() seeks to its start before parsing any fields.
    let mut archive = ZipIterable::try_new(reader, Default::default())?;
    let files = archive.files()?;
    let count = files.len();
    let reader = files.reader_mut();
    let mut entries = Vec::new();
    let mut extra = Vec::new();
    for _ in 0..count {
        let mut header = [0; 46];
        reader.read_exact(&mut header)?;
        ensure!(&header[..4] == b"PK\x01\x02", "无效的 ZIP 中央目录条目");
        let field = |offset: usize| u16::from_le_bytes([header[offset], header[offset + 1]]);
        let mut raw = vec![0; usize::from(field(28))];
        reader.read_exact(&mut raw)?;
        extra.resize(usize::from(field(30)), 0);
        reader.read_exact(&mut extra)?;
        reader.seek_relative(i64::from(field(32)))?;
        let mut utf8 = field(8) & UTF8_FLAG != 0;
        if !utf8 && let Some(path) = unicode_path(&extra, &raw) {
            raw = path.to_vec();
            utf8 = true;
        }
        entries.push(Entry { raw, utf8 });
    }
    Ok(entries)
}

fn unicode_path<'a>(mut extra: &'a [u8], raw: &[u8]) -> Option<&'a [u8]> {
    while let [id0, id1, len0, len1, rest @ ..] = extra {
        let len = usize::from(u16::from_le_bytes([*len0, *len1]));
        let (data, next) = rest.split_at_checked(len)?;
        if u16::from_le_bytes([*id0, *id1]) == 0x7075
            && let [1, crc @ ..] = data
            && let Some((expected, path)) = crc.split_at_checked(4)
            && expected == crc32fast::hash(raw).to_le_bytes()
            && std::str::from_utf8(path).is_ok()
        {
            return Some(path);
        }
        extra = next;
    }
    None
}
