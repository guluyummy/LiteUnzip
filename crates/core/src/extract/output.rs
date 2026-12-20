use anyhow::{Context, Result};
use rustix::fs::{
    AtFlags, Mode, OFlags, RenameFlags, mkdirat, open, openat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;
use std::collections::HashSet;
use std::fs::File;
use std::path::{Component, Path, PathBuf};

const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

#[derive(Default)]
pub(super) struct Destination {
    pub(super) dir: Option<File>,
    created: Vec<(File, std::ffi::OsString)>,
}

impl Drop for Destination {
    fn drop(&mut self) {
        // Only remove directories we created and only if still empty.
        for (parent, name) in self.created.iter().rev() {
            let _ = unlinkat(parent, name, AtFlags::REMOVEDIR);
        }
    }
}

// Traverse one component per syscall so NOFOLLOW covers every ancestor.
pub(super) fn destination(path: &Path, create: bool) -> Result<Destination> {
    let mut result = Destination::default();
    let mut dir = File::from(open(
        if path.is_absolute() { "/" } else { "." },
        DIR,
        Mode::empty(),
    )?);
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        if matches!(part, Component::RootDir | Component::CurDir) {
            continue;
        }
        let name = part.as_os_str();
        dir = match openat(&dir, name, DIR, Mode::empty()) {
            Err(Errno::NOENT) if !create => {
                // A later '..' could re-enter an existing directory with conflicts.
                anyhow::ensure!(
                    !parts.any(|p| p == Component::ParentDir),
                    "不存在的目标目录后不能包含 .."
                );
                return Ok(result);
            }
            Err(Errno::NOENT) => {
                let parent = dir.try_clone()?;
                mkdirat(&dir, name, Mode::RWXU)?;
                result.created.push((parent, name.into()));
                openat(&dir, name, DIR, Mode::empty())?.into()
            }
            result => result
                .with_context(|| format!("无法安全打开目标目录 {part:?}"))?
                .into(),
        };
    }
    result.dir = Some(dir);
    Ok(result)
}

pub(super) fn available(dir: Option<&File>, root: &Path, single_file: bool) -> Result<PathBuf> {
    let Some(dir) = dir else {
        return Ok(root.into());
    };
    let mut candidate = root.to_owned();
    let stem = if single_file {
        root.file_stem().unwrap()
    } else {
        root.as_os_str()
    };
    for n in 1u64.. {
        match statat(dir, &candidate, AtFlags::SYMLINK_NOFOLLOW) {
            Err(Errno::NOENT) => return Ok(candidate),
            Err(e) => return Err(e.into()),
            Ok(_) => (),
        }
        candidate = PathBuf::from(format!("{} ({n})", stem.to_string_lossy()));
        if single_file && let Some(ext) = root.extension() {
            candidate.as_mut_os_string().push(".");
            candidate.as_mut_os_string().push(ext);
        }
    }
    unreachable!()
}

pub(super) struct Stage<'a> {
    parent: &'a File,
    name: String,
    dir: File,
    directories: HashSet<PathBuf>,
    created: Vec<(PathBuf, AtFlags)>,
}

impl<'a> Stage<'a> {
    pub(super) fn new(parent: &'a File) -> Result<Self> {
        let random = getrandom::u64().map_err(|e| anyhow::anyhow!("随机数生成失败 {e}"))?;
        let name = format!(".zip-{random:016x}");
        mkdirat(parent, name.as_str(), Mode::RWXU)?;
        let dir = openat(parent, name.as_str(), DIR, Mode::empty()).inspect_err(|_| {
            let _ = unlinkat(parent, name.as_str(), AtFlags::REMOVEDIR);
        })?;
        Ok(Self {
            parent,
            name,
            dir: dir.into(),
            directories: HashSet::new(),
            created: Vec::new(),
        })
    }

    pub(super) fn directory(&mut self, path: &Path) -> Result<File> {
        let mut dir = self.dir.try_clone()?;
        let mut prefix = PathBuf::new();
        for part in path.iter() {
            prefix.push(part);
            // An unexpected EEXIST also catches aliases on case-insensitive volumes.
            if self.directories.insert(prefix.clone()) {
                mkdirat(&dir, part, Mode::RWXU)?;
                self.created.push((prefix.clone(), AtFlags::REMOVEDIR));
            }
            dir = openat(&dir, part, DIR, Mode::empty())?.into();
        }
        Ok(dir)
    }

    pub(super) fn file(&mut self, path: &Path) -> Result<File> {
        let parent = self.directory(path.parent().unwrap())?;
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let file = openat(
            parent,
            path.file_name().unwrap(),
            flags,
            Mode::RUSR | Mode::WUSR,
        )?;
        self.created.push((path.into(), AtFlags::empty()));
        Ok(file.into())
    }

    pub(super) fn publish(mut self, root: &Path) -> Result<()> {
        renameat_with(&self.dir, root, self.parent, root, RenameFlags::NOREPLACE)
            .context("无法独占发布解压结果")?;
        self.created.clear();
        Ok(())
    }
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        for (path, flags) in self.created.iter().rev() {
            // Walk again rather than passing a long path to unlinkat (PATH_MAX).
            let parent = path
                .parent()
                .unwrap()
                .iter()
                .fold(self.dir.try_clone(), |dir, part| {
                    Ok(File::from(openat(dir?, part, DIR, Mode::empty())?))
                });
            if let Ok(dir) = parent {
                let _ = unlinkat(dir, path.file_name().unwrap(), *flags);
            }
        }
        let _ = unlinkat(self.parent, self.name.as_str(), AtFlags::REMOVEDIR);
    }
}
