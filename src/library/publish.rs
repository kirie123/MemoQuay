use super::Pages;
use crate::{
    document::digest,
    error,
    files::{atomic, directory, no_link, read_small},
    Result,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const LIMIT: u64 = 32 * 1024 * 1024;

fn safe(root: &Path, name: &str) -> Result<PathBuf> {
    if matches!(name, "README.md" | "个人档案.md") {
        return Ok(root.join(name));
    }
    let (folder, file) = name.split_once('/').ok_or("无效目录项")?;
    if !matches!(folder, "项目" | "主题" | "分类" | "月份" | "年度")
        || !file.strip_suffix(".md").is_some_and(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '~')
        })
    {
        return Err("无效知识库文件名".into());
    }
    let dir = root.join(folder);
    no_link(&dir)?;
    Ok(dir.join(file))
}

pub(super) fn write(root: &Path, pages: &Pages) -> Result<Vec<String>> {
    let root = root.join("个人知识库");
    directory(&root)?;
    let manifest = root.join(".managed.json");
    let old = if manifest.try_exists().map_err(error)? {
        read_small(&manifest, LIMIT)?
    } else {
        "{}".into()
    };
    let mut hashes: BTreeMap<String, String> = serde_json::from_str(&old).map_err(error)?;
    let mut warnings = Vec::new();
    for name in hashes.keys().cloned().collect::<Vec<_>>() {
        if pages.contains_key(&name) {
            continue;
        }
        let p = safe(&root, &name)?;
        no_link(&p)?;
        if p.try_exists().map_err(error)? {
            if digest(read_small(&p, LIMIT)?.as_bytes()) == hashes[&name] {
                fs::remove_file(p).map_err(error)?;
            } else {
                warnings.push(format!("已保留手改文件，可能仍含旧记录：{name}"));
            }
        }
        hashes.remove(&name);
    }
    for (name, content) in pages {
        let p = safe(&root, name)?;
        no_link(&p)?;
        let hash = digest(content.as_bytes());
        let exists = p.try_exists().map_err(error)?;
        if exists {
            let current = digest(read_small(&p, LIMIT)?.as_bytes());
            if hashes.get(name) != Some(&current) {
                warnings.push(format!("已保留手改或同名文件：{name}"));
                continue;
            }
            if current == hash {
                continue;
            }
        }
        atomic(&p, content.as_bytes(), exists)?;
        hashes.insert(name.clone(), hash);
    }
    let output = serde_json::to_string(&hashes).map_err(error)?;
    if output != old {
        atomic(&manifest, output.as_bytes(), true)?;
    }
    Ok(warnings)
}
