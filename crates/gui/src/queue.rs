use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Queue {
    pub pending: VecDeque<PathBuf>,
    pub history: Vec<(PathBuf, Status)>,
    pub running: bool,
    pub in_batch: bool,
    pub destination: Option<PathBuf>,
    seen: HashSet<PathBuf>,
}

pub enum Status {
    Done(PathBuf),
    Failed(String),
    Cancelled,
}

impl Queue {
    pub fn active(&self) -> bool {
        self.in_batch
    }
    pub fn append(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut added = std::collections::HashMap::new();
        for path in paths {
            let key = volume_key(&path);
            if self.seen.insert(key.clone()) {
                added.insert(key, self.pending.len());
                self.pending.push_back(path);
            } else if let Some(&index) = added.get(&key)
                && is_first_volume(&path)
            {
                self.pending[index] = path;
            }
        }
    }
    pub fn cancel_pending(&mut self) {
        self.history
            .extend(self.pending.drain(..).map(|p| (p, Status::Cancelled)));
    }
}

// Prefer an explicitly supplied first volume without changing the order of groups.
fn is_first_volume(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if let Some(stem) = lower
        .strip_suffix(".rar")
        .or_else(|| lower.strip_suffix(".exe"))
    {
        return stem
            .rsplit_once(".part")
            .is_none_or(|(_, number)| number.parse::<u32>() == Ok(1));
    }
    if let Some((_, ext)) = lower.rsplit_once('.')
        && (3..=4).contains(&ext.len())
        && ext.bytes().all(|b| b.is_ascii_digit())
    {
        return ext.parse::<u32>() == Ok(1);
    }
    false
}

fn volume_key(path: &Path) -> PathBuf {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return path.to_owned();
    };
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return path.to_owned();
    };
    if ext.eq_ignore_ascii_case("rar") || ext.eq_ignore_ascii_case("exe") {
        if let Some((base, part)) = stem.rsplit_once('.')
            && let Some(digits) = part.to_ascii_lowercase().strip_prefix("part")
            && !digits.is_empty()
            && digits.bytes().all(|c| c.is_ascii_digit())
        {
            return path.with_file_name(format!("{base}.part1.rar"));
        }
        if ext.eq_ignore_ascii_case("rar") {
            return path.with_file_name(format!("{stem}.rar"));
        }
    }
    if ext.len() == 3
        && matches!(ext.as_bytes()[0], b'r' | b'R')
        && ext.as_bytes()[1..].iter().all(u8::is_ascii_digit)
    {
        return path.with_file_name(format!("{stem}.rar"));
    }
    if let Some(first) = zip_names::split_first_volume(path) {
        return first;
    }
    path.to_owned()
}

#[test]
fn volumes_keep_first_seen_order_and_parent() {
    let mut q = Queue::default();
    q.append(
        [
            "a/x.part02.rar",
            "b/x.part1.rar",
            "a/x.PART01.RAR",
            "y.r00",
            "y.rar",
            "s.7z.002",
            "s.7z.001",
            "z.zip",
            "z.zip",
        ]
        .map(PathBuf::from),
    );
    assert_eq!(
        q.pending,
        [
            "a/x.PART01.RAR",
            "b/x.part1.rar",
            "y.rar",
            "s.7z.001",
            "z.zip",
        ]
        .map(PathBuf::from)
    );
}
