//! Transparent `Read + Seek` reader over single files or `.001`/`.002`... split archives.

use anyhow::{Context, Result, ensure};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Unified archive byte source: either a regular file or a logical concatenation of
/// `.001`, `.002`, ... split volumes.
pub(crate) enum ArchiveReader {
    Single(File),
    Split(SplitFile),
}

impl ArchiveReader {
    /// Opens `path`, automatically stitching consecutive `.001`/`.002`... volumes when
    /// `path` ends with a 3-digit numeric split extension (e.g. `archive.7z.001` or `.002`).
    ///
    /// Returns `(reader, logical_path, volume_count)`:
    /// - For a single file: `(Single(file), path, 1)`
    /// - For split `.NNN` files: `(Split(split), base_path_without_nnn, volumes)`
    pub(crate) fn open(path: &Path) -> Result<(Self, PathBuf, usize)> {
        if let Some((base, width)) = split_base(path) {
            let first = part_path(&base, 1, width);
            ensure!(
                first.is_file(),
                "缺少分卷首卷：{}",
                first.file_name().unwrap_or_default().to_string_lossy()
            );
            let mut parts = Vec::new();
            let mut total_len = 0u64;
            for n in 1..=9999usize {
                let candidate = part_path(&base, n, width);
                if !candidate.is_file() {
                    break;
                }
                let len = std::fs::metadata(&candidate)
                    .with_context(|| format!("无法读取分卷 {}", candidate.display()))?
                    .len();
                let start = total_len;
                total_len = total_len.checked_add(len).context("分卷总大小超出范围")?;
                parts.push(Volume {
                    path: candidate,
                    start,
                    len,
                });
            }
            ensure!(!parts.is_empty(), "未找到有效分卷");
            let count = parts.len();
            let first_file = File::open(&parts[0].path)
                .with_context(|| format!("无法打开 {}", parts[0].path.display()))?;
            let split = SplitFile {
                parts,
                total_len,
                pos: 0,
                active_index: 0,
                active_file: first_file,
            };
            return Ok((Self::Split(split), base, count));
        }

        let file = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
        Ok((Self::Single(file), path.to_path_buf(), 1))
    }

    pub(crate) fn len(&self) -> io::Result<u64> {
        match self {
            Self::Single(f) => Ok(f.metadata()?.len()),
            Self::Split(s) => Ok(s.total_len),
        }
    }
}

impl Read for ArchiveReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Single(f) => f.read(buf),
            Self::Split(s) => s.read(buf),
        }
    }
}

impl Seek for ArchiveReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Single(f) => f.seek(pos),
            Self::Split(s) => s.seek(pos),
        }
    }
}

struct Volume {
    path: PathBuf,
    start: u64,
    len: u64,
}

pub(crate) struct SplitFile {
    parts: Vec<Volume>,
    total_len: u64,
    pos: u64,
    active_index: usize,
    active_file: File,
}

impl SplitFile {
    fn ensure_volume(&mut self, index: usize, offset: u64) -> io::Result<()> {
        if self.active_index != index {
            self.active_file = File::open(&self.parts[index].path)?;
            self.active_index = index;
        }
        self.active_file.seek(SeekFrom::Start(offset))?;
        Ok(())
    }

    fn locate(&self, pos: u64) -> Option<(usize, u64)> {
        if pos >= self.total_len {
            return None;
        }
        let idx = self
            .parts
            .partition_point(|v| v.start.saturating_add(v.len) <= pos);
        let vol = self.parts.get(idx)?;
        Some((idx, pos - vol.start))
    }
}

impl Read for SplitFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.pos >= self.total_len {
            return Ok(0);
        }
        let Some((idx, offset)) = self.locate(self.pos) else {
            return Ok(0);
        };
        if self.active_index != idx {
            self.ensure_volume(idx, offset)?;
        }
        let remaining_in_part = self.parts[idx].len - offset;
        let to_read = (buf.len() as u64).min(remaining_in_part) as usize;
        let n = self.active_file.read(&mut buf[..to_read])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for SplitFile {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let next = match from {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
            SeekFrom::End(d) => i128::from(self.total_len) + i128::from(d),
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek before start of split archive",
            ));
        }
        let next = u64::try_from(next)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "seek position overflow"))?;
        self.pos = next;
        if let Some((idx, offset)) = self.locate(next) {
            self.ensure_volume(idx, offset)?;
        }
        Ok(self.pos)
    }
}

/// If `path` is a `.001` / `.002` ... split volume, returns `(base_path_without_ext, digit_width)`.
/// Example: `/tmp/demo.7z.002` -> `Some((PathBuf::from("/tmp/demo.7z"), 3))`.
pub fn split_base(path: &Path) -> Option<(PathBuf, usize)> {
    let ext = path.extension()?.to_str()?;
    let width = ext.len();
    if !(3..=4).contains(&width) || !ext.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num: usize = ext.parse().ok()?;
    if num == 0 {
        return None;
    }
    let base = path.with_extension("");
    base.file_name()?;
    Some((base, width))
}

/// Returns the `.001` first-volume path if `path` is a numeric split volume.
pub fn split_first_volume(path: &Path) -> Option<PathBuf> {
    let (base, width) = split_base(path)?;
    Some(part_path(&base, 1, width))
}

fn part_path(base: &Path, number: usize, width: usize) -> PathBuf {
    let mut os = base.as_os_str().to_os_string();
    os.push(format!(".{number:0width$}"));
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_reader_reads_and_seeks_across_volumes() {
        let tmp = tempfile::tempdir().unwrap();
        let p1 = tmp.path().join("demo.bin.001");
        let p2 = tmp.path().join("demo.bin.002");
        let p3 = tmp.path().join("demo.bin.003");
        std::fs::write(&p1, b"hello ").unwrap();
        std::fs::write(&p2, b"split ").unwrap();
        std::fs::write(&p3, b"world!").unwrap();

        // Opening from part 2 resolves to part 1 and strips `.002` from logical path.
        let (mut reader, logical, count) = ArchiveReader::open(&p2).unwrap();
        assert_eq!(count, 3);
        assert_eq!(logical, tmp.path().join("demo.bin"));
        assert_eq!(reader.len().unwrap(), 18);

        let mut full = Vec::new();
        reader.read_to_end(&mut full).unwrap();
        assert_eq!(full, b"hello split world!");

        // Seek backwards across volume boundary.
        reader.seek(SeekFrom::End(-8)).unwrap();
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, b"t world!");

        reader.seek(SeekFrom::Start(4)).unwrap();
        let mut mid = [0u8; 5];
        reader.read_exact(&mut mid).unwrap();
        assert_eq!(&mid, b"o spl");
    }

    #[test]
    fn missing_first_split_volume_reports_clear_error() {
        let tmp = tempfile::tempdir().unwrap();
        let p2 = tmp.path().join("demo.7z.002");
        std::fs::write(&p2, b"data").unwrap();
        let err = ArchiveReader::open(&p2).err().unwrap();
        assert!(err.to_string().contains("缺少分卷首卷"));
    }
}
