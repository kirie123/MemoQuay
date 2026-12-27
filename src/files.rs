use crate::{document::*, error, Result};
use serde::Serialize;
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

#[derive(Debug, Clone)]
pub struct Store {
    pub(crate) root: PathBuf,
    pub(crate) profile: Option<PathBuf>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    #[serde(flatten)]
    pub meta: Meta,
    pub warnings: Vec<String>,
}

pub(crate) fn home() -> Result<PathBuf> {
    ["USERPROFILE", "HOME"]
        .into_iter()
        .find_map(|k| env::var_os(k).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .ok_or_else(|| "未找到用户目录".into())
}

fn configured(k: &str) -> Option<PathBuf> {
    env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub(crate) fn absolute(p: &Path) -> Result<()> {
    if !p.is_absolute() || p.components().any(|v| matches!(v, Component::ParentDir)) {
        return Err("请使用不含 .. 的绝对路径".into());
    }
    #[cfg(windows)]
    if !matches!(p.components().next(),Some(Component::Prefix(v)) if matches!(v.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)))
        || p.components()
            .any(|v| matches!(v,Component::Normal(n) if n.to_string_lossy().contains(':')))
    {
        return Err("请使用本机磁盘路径".into());
    }
    Ok(())
}

pub(crate) fn no_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => check_metadata(&meta, path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(error(e)),
    }
}

pub(crate) fn check_metadata(meta: &fs::Metadata, path: &Path) -> Result<()> {
    #[cfg(windows)]
    let special = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let special = false;
    if special || meta.is_symlink() || (!meta.is_file() && !meta.is_dir()) {
        return Err(format!("拒绝链接或特殊文件：{}", path.display()));
    }
    Ok(())
}

pub(crate) fn directory(dir: &Path) -> Result<()> {
    no_link(dir)?;
    if !dir.is_dir() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(dir).map_err(error)?;
        no_link(dir)?;
    }
    Ok(())
}

pub(crate) fn read_small(p: &Path, max: u64) -> Result<String> {
    no_link(p)?;
    let f = File::open(p).map_err(|e| format!("无法读取 {}：{e}", p.display()))?;
    if !f.metadata().map_err(error)?.is_file() {
        return Err("仅支持普通文件".into());
    }
    let mut data = String::new();
    f.take(max + 1)
        .read_to_string(&mut data)
        .map_err(|e| format!("请使用 UTF-8 文本：{e}"))?;
    if data.len() as u64 > max {
        return Err(format!("文件超过 {} 字节限制", max));
    }
    Ok(data)
}

pub(crate) fn atomic(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    no_link(path)?;
    let dir = path.parent().ok_or("找不到上级目录")?;
    directory(dir)?;
    let mut temp = NamedTempFile::new_in(dir).map_err(error)?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(error)?;
    if replace {
        temp.persist(path).map_err(error)?;
    } else {
        temp.persist_noclobber(path).map_err(error)?;
    }
    #[cfg(unix)]
    File::open(dir).and_then(|d| d.sync_all()).map_err(error)?;
    Ok(())
}

impl Store {
    pub fn profile(root: impl AsRef<Path>) -> Result<Self> {
        let p = root.as_ref();
        absolute(p)?;
        Ok(Self {
            root: p.join("memory"),
            profile: Some(p.into()),
        })
    }

    pub fn isolated(root: impl AsRef<Path>) -> Result<Self> {
        let p = root.as_ref();
        absolute(p)?;
        Ok(Self {
            root: p.into(),
            profile: None,
        })
    }

    pub fn from_env() -> Result<Self> {
        if let Some(p) = configured("MEMOQUAY_DIR") {
            return Self::isolated(p);
        }
        if let Some(p) = configured("MEMOQUAY_HOME") {
            return Self::profile(p);
        }
        Self::profile(home()?.join(".memoquay"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn available(&self) -> Result<()> {
        if let Some(root) = &self.profile {
            no_link(root)?;
            if root
                .join("transfers/maintenance")
                .try_exists()
                .map_err(error)?
            {
                return Err("个人数据维护中，退出维护后重试".into());
            }
        }
        no_link(&self.root)
    }

    pub(crate) fn lock(&self) -> Result<File> {
        self.lock_path(".service.lock")
    }

    pub(crate) fn history_lock(&self) -> Result<File> {
        self.lock_path(".history.lock")
    }

    fn lock_path(&self, name: &str) -> Result<File> {
        self.available()?;
        directory(&self.root)?;
        let path = self.root.join(name);
        no_link(&path)?;
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(error)?;
        let start = Instant::now();
        loop {
            match fs2::FileExt::try_lock_exclusive(&f) {
                Ok(()) => break,
                Err(e)
                    if e.raw_os_error() == fs2::lock_contended_error().raw_os_error()
                        && start.elapsed() < Duration::from_secs(12) =>
                {
                    std::thread::sleep(Duration::from_millis(15))
                }
                Err(e) => return Err(format!("记忆服务繁忙，稍后重试：{e}")),
            }
        }
        self.available()?;
        Ok(f)
    }

    pub(crate) fn assets(&self) -> Result<PathBuf> {
        if let Some(p) = &self.profile {
            let base = p.join("attachments");
            no_link(&base)?;
            let dir = base.join("portable");
            no_link(&dir)?;
            Ok(dir)
        } else {
            let dir = self.root.join(".assets");
            no_link(&dir)?;
            Ok(dir)
        }
    }

    pub(crate) fn path(&self, slug: &str) -> Result<PathBuf> {
        validate_slug(slug)?;
        let path = self.root.join(format!("{slug}.md"));
        no_link(&path)?;
        Ok(path)
    }

    pub(crate) fn load(&self, slug: &str) -> Result<Entry> {
        let raw = read_small(&self.path(slug)?, TEXT_LIMIT)?;
        let mut entry = parse(slug, &raw, self.profile.is_some())?;
        if let Some(asset) = &entry.meta.asset {
            let p = self.assets()?.join(asset.key()?);
            no_link(&p)?;
            if p.is_file() {
                entry.asset_path = Some(p);
            }
        }
        Ok(entry)
    }

    pub fn read(&self, slug: &str) -> Result<Entry> {
        let _lock = self.lock()?;
        self.load(slug)
    }

    pub fn save(&self, input: Save) -> Result<Change> {
        let _lock = self.lock()?;
        self.save_locked(input, None)
    }

    pub(crate) fn save_locked(&self, input: Save, asset: Option<Asset>) -> Result<Change> {
        let explicit = input
            .slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut slug = explicit
            .map(str::to_owned)
            .unwrap_or_else(|| slugify(&input.title));
        validate_slug(&slug)?;
        let mut db = self.db()?;
        let mut warnings = self.refresh(&mut db, false)?;
        let base = slug.clone();
        let mut suffix = 1;
        let mut old = None;
        loop {
            let path = self.path(&slug)?;
            let found = path.try_exists().map_err(error)?;
            let collision: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM docs WHERE slug_key=?1 AND slug<>?2)",
                    rusqlite::params![normalize(&slug), slug],
                    |r| r.get(0),
                )
                .map_err(error)?;
            if !found && !collision {
                break;
            }
            if explicit.is_some() {
                if collision {
                    return Err("标识与现有记忆大小写或 Unicode 规范冲突".into());
                }
                let prior = self.load(&slug)?;
                if input.revision.as_deref() != Some(prior.meta.revision.as_str()) {
                    return Err("记忆已更改，请重新读取并携带当前 revision".into());
                }
                old = Some(prior);
                break;
            }
            suffix += 1;
            slug = format!("{base}-{suffix}");
        }
        if old.is_none() && input.revision.is_some() {
            return Err("记忆已被删除，不能覆盖".into());
        }
        let replace = old.is_some();
        let mut entry = build(slug.clone(), input, old, asset)?;
        let raw = serialize(&entry, self.profile.is_some())?;
        let path = self.path(&slug)?;
        self.available()?;
        atomic(&path, raw.as_bytes(), replace)?;
        entry.meta.revision = digest(raw.as_bytes());
        match self.index_one(&mut db, &entry, &path) {
            Ok(()) => warnings.extend(self.publish_or_warn(&db)),
            Err(e) => warnings.push(format!("原文已保存，索引将在下次访问时重试：{e}")),
        }
        Ok(Change {
            meta: entry.meta,
            warnings,
        })
    }

    pub fn delete(&self, slug: &str, revision: &str) -> Result<Vec<String>> {
        let _lock = self.lock()?;
        let mut db = self.db()?;
        let mut warnings = self.refresh(&mut db, false)?;
        let current = self.load(slug)?;
        if revision != current.meta.revision {
            return Err("记忆已更改，请重新读取后再删除".into());
        }
        self.available()?;
        fs::remove_file(self.path(slug)?).map_err(error)?;
        if let Err(e) = self.remove_doc(&mut db, slug) {
            warnings.push(format!("原文已删除，索引需刷新：{e}"));
        } else {
            warnings.extend(self.publish_or_warn(&db));
        }
        Ok(warnings)
    }
}
