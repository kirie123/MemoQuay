use crate::{error, Result};
use chrono::{DateTime, Local, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, path::PathBuf};
use unicode_normalization::UnicodeNormalization;

pub const TEXT_LIMIT: u64 = 16 * 1024 * 1024;
pub const KINDS: &[&str] = &["note", "article", "image", "video", "audio", "document"];
pub const CATEGORIES: &[&str] = &[
    "preference",
    "decision",
    "outcome",
    "lesson",
    "plan",
    "project",
    "fact",
    "reference",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Asset {
    pub filename: String,
    pub sha256: String,
    pub bytes: u64,
    pub ext: String,
}

impl Asset {
    pub(crate) fn key(&self) -> Result<String> {
        if self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || self.ext.is_empty()
            || self.ext.len() > 12
            || !self.ext.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err("附件标识无效".into());
        }
        Ok(format!("{}.{}", self.sha256, self.ext))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub slug: String,
    pub title: String,
    pub tags: Vec<String>,
    pub created: String,
    pub updated: String,
    pub summary: String,
    pub revision: String,
    pub kind: String,
    pub category: String,
    pub pinned: bool,
    pub project: String,
    pub occurred_on: String,
    pub source: String,
    pub asset: Option<Asset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(flatten)]
    pub meta: Meta,
    pub content: String,
    pub asset_path: Option<PathBuf>,
    #[serde(skip)]
    pub(crate) extra: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Save {
    pub title: String,
    pub content: String,
    pub slug: Option<String>,
    pub revision: Option<String>,
    pub tags: Option<Vec<String>>,
    pub kind: Option<String>,
    pub category: Option<String>,
    pub pinned: Option<bool>,
    pub project: Option<String>,
    pub occurred_on: Option<String>,
    pub source: Option<String>,
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn normalize(text: &str) -> String {
    text.nfkc().flat_map(char::to_lowercase).collect()
}

pub fn short(text: &str, len: usize) -> String {
    let mut iter = text.chars();
    let mut s: String = iter.by_ref().take(len).collect();
    if iter.next().is_some() {
        s.push('…');
    }
    s
}

pub(crate) fn summary(content: &str) -> String {
    let line = content
        .lines()
        .map(|s| s.trim().trim_start_matches('#').trim())
        .find(|s| !s.is_empty())
        .unwrap_or("");
    short(line, 100)
}

pub(crate) fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(crate) fn date(timestamp: &str) -> String {
    if let Ok(t) = DateTime::parse_from_rfc3339(timestamp) {
        return t.with_timezone(&Local).format("%Y-%m-%d").to_string();
    }
    timestamp
        .get(..10)
        .filter(|s| valid_day(s))
        .unwrap_or("")
        .to_owned()
}

fn valid_day(s: &str) -> bool {
    s.len() == 10 && NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

pub(crate) fn validate_slug(slug: &str) -> Result<()> {
    let stem = slug.split('.').next().unwrap_or("").to_uppercase();
    if slug.trim().is_empty()
        || slug.starts_with('.')
        || slug.ends_with(['.', ' '])
        || slug.len() > 252
        || slug
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    {
        return Err("记忆标识必须为可移植的单个文件名".into());
    }
    Ok(())
}

pub(crate) fn slugify(title: &str) -> String {
    let text = normalize(title);
    let stem = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let mut slug: String = stem.chars().take(54).collect();
    if slug.is_empty() {
        slug = format!("m-{}", &digest(title.as_bytes())[..12]);
    }
    if validate_slug(&slug).is_err() {
        slug.insert_str(0, "m-");
    }
    slug.trim_end_matches('-').to_owned()
}

fn unquote(s: &str) -> String {
    serde_json::from_str::<String>(s).unwrap_or_else(|_| s.trim_matches('"').to_string())
}

fn parse_tags(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_else(|_| {
        s.trim_matches(['[', ']'])
            .split(',')
            .map(|v| unquote(v.trim()))
            .filter(|t| !t.is_empty())
            .collect()
    })
}

pub(crate) fn infer(text: &str) -> &'static str {
    if text.contains(['?', '？'])
        || [
            "能否",
            "是否",
            "还没",
            "没能",
            "没有完成",
            "没有交付",
            "未能",
            "未通过",
            "未交付",
            "未上线",
            "尚待",
            "暂未",
            "假设",
            "如果",
            "计划中",
            "预计",
            "将会",
            "还没有",
            "待确认",
            "not yet",
            "didn't",
            "did not",
            "if i ",
        ]
        .iter()
        .any(|phrase| text.contains(phrase))
    {
        return "fact";
    }
    for (label, clues) in [
        (
            "plan",
            &[
                "计划",
                "准备",
                "待办",
                "下一步",
                "打算",
                "还需",
                "尚未",
                "未完成",
                "希望",
                "想要",
                "拟于",
                "目标是",
                "todo",
                "i plan",
                "i want",
            ][..],
        ),
        (
            "preference",
            &[
                "偏好",
                "我喜欢",
                "我习惯",
                "我更愿意",
                "我不喜欢",
                "我倾向",
                "i prefer",
            ],
        ),
        (
            "decision",
            &[
                "决定",
                "确定采用",
                "选择了",
                "明确采用",
                "不再使用",
                "we decided",
                "i decided",
            ],
        ),
        (
            "lesson",
            &[
                "教训",
                "经验",
                "复盘",
                "踩坑",
                "根因",
                "学到",
                "注意事项",
                "lesson learned",
            ],
        ),
        (
            "outcome",
            &[
                "已完成",
                "完成了",
                "已经完成",
                "已实现",
                "已上线",
                "上线了",
                "已发布",
                "发布了",
                "已交付",
                "交付了",
                "已通过",
                "拿到了",
                "我完成",
                "i shipped",
                "i finished",
            ],
        ),
    ] {
        if clues.iter().any(|s| text.contains(s)) {
            return label;
        }
    }
    "fact"
}

fn field(s: &str, max: usize) -> Result<String> {
    if s.chars().count() > max || s.chars().any(char::is_control) {
        return Err(format!("字段含控制字符或超过 {max} 字"));
    }
    Ok(s.trim().to_owned())
}

pub(crate) fn checked_source(s: &str) -> Result<String> {
    let value = field(s, 2048)?;
    if !value.is_empty() {
        let parsed = url::Url::parse(&value).map_err(|_| "来源请填写完整的 HTTP 或 HTTPS URL")?;
        if !matches!(parsed.scheme(), "http" | "https")
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err("仅支持不含认证信息的网页来源".into());
        }
    }
    Ok(value)
}

pub(crate) fn build(
    slug: String,
    input: Save,
    old: Option<Entry>,
    asset: Option<Asset>,
) -> Result<Entry> {
    let title = field(&input.title, 300)?;
    let content = input.content.trim().to_string();
    if title.is_empty()
        || content.is_empty()
        || content.contains('\0')
        || content.len() as u64 > TEXT_LIMIT
    {
        return Err("标题和正文不能为空，正文应为 16 MiB 以内的文本".into());
    }
    let previous = old.as_ref().map(|v| &v.meta);
    let now = now();
    let created = previous
        .filter(|m| !m.created.is_empty())
        .map(|m| m.created.clone())
        .unwrap_or_else(|| now.clone());
    let kind = input
        .kind
        .or_else(|| previous.map(|m| m.kind.clone()))
        .unwrap_or_else(|| "note".into());
    if !KINDS.contains(&kind.as_str())
        || (asset.is_none()
            && previous.is_none_or(|m| m.asset.is_none())
            && !matches!(kind.as_str(), "note" | "article"))
    {
        return Err("文件类型必须由导入接口确定".into());
    }
    if previous.is_some_and(|m| m.asset.is_some() && m.kind != kind) {
        return Err("不能修改文件记忆的类型".into());
    }
    let pinned = input
        .pinned
        .unwrap_or_else(|| previous.is_some_and(|m| m.pinned));
    if pinned && kind != "note" {
        return Err("只可置顶明确记录的文字记忆".into());
    }
    if input.tags.as_ref().is_some_and(|tags| tags.len() > 32) {
        return Err("标签最多 32 个".into());
    }
    let mut tags = Vec::new();
    let mut seen = HashSet::new();
    for raw in input
        .tags
        .or_else(|| previous.map(|m| m.tags.clone()))
        .unwrap_or_default()
    {
        let t = field(&raw, 80)?;
        if !t.is_empty() && seen.insert(normalize(&t)) {
            tags.push(t);
        }
    }
    let project = field(
        &input
            .project
            .or_else(|| previous.map(|m| m.project.clone()))
            .unwrap_or_default(),
        120,
    )?;
    let source = match input.source {
        Some(s) => checked_source(&s)?,
        None => previous.map(|m| m.source.clone()).unwrap_or_default(),
    };
    let mut occurred_on = input
        .occurred_on
        .or_else(|| previous.map(|m| m.occurred_on.clone()))
        .unwrap_or_default();
    if occurred_on.is_empty() {
        occurred_on = date(&created);
    }
    if !occurred_on.is_empty() && !valid_day(&occurred_on) {
        return Err("日期应为 YYYY-MM-DD".into());
    }
    if kind != "note"
        && input
            .category
            .as_deref()
            .is_some_and(|v| !v.is_empty() && v != "reference")
    {
        return Err("文件和文章只能归为参考资料".into());
    }
    let category = input
        .category
        .or_else(|| {
            previous
                .filter(|m| m.kind == kind)
                .map(|m| m.category.clone())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if kind != "note" {
                "reference".into()
            } else {
                infer(&normalize(&format!(
                    "{title} {} {}",
                    tags.join(" "),
                    summary(&content)
                )))
                .into()
            }
        });
    if !CATEGORIES.contains(&category.as_str()) {
        return Err("未知知识类别".into());
    }
    if pinned && category == "reference" {
        return Err("资料不会自动带入对话，不能置顶".into());
    }
    let asset = asset.or_else(|| previous.and_then(|m| m.asset.clone()));
    let meta = Meta {
        slug,
        title,
        tags,
        created,
        updated: now,
        summary: summary(&content),
        revision: String::new(),
        kind,
        category,
        pinned,
        project,
        occurred_on,
        source,
        asset,
        excerpt: None,
    };
    Ok(Entry {
        meta,
        content,
        asset_path: None,
        extra: old.map(|v| v.extra).unwrap_or_default(),
    })
}

fn link(asset: &Asset, personal: bool) -> Result<String> {
    let base = if personal {
        "../attachments/portable"
    } else {
        ".assets"
    };
    Ok(format!("[原件]({base}/{})", asset.key()?))
}

pub(crate) fn serialize(entry: &Entry, personal: bool) -> Result<String> {
    let m = &entry.meta;
    let mut raw = format!(
        "---\ntitle: {}\ntags: {}\ncreated: {}\nupdated: {}\ntype: {}\nkind: {}\n",
        serde_json::to_string(&m.title).map_err(error)?,
        serde_json::to_string(&m.tags).map_err(error)?,
        m.created,
        m.updated,
        m.category,
        m.kind
    );
    if m.pinned {
        raw.push_str("_pinned: true\n");
    }
    for (key, value) in [
        ("project", &m.project),
        ("occurred_on", &m.occurred_on),
        ("source", &m.source),
    ] {
        if !value.is_empty() {
            raw.push_str(&format!(
                "{key}: {}\n",
                serde_json::to_string(value).map_err(error)?
            ));
        }
    }
    if let Some(asset) = &m.asset {
        raw.push_str(&format!(
            "_asset: {}\n",
            serde_json::to_string(asset).map_err(error)?
        ));
    }
    for line in &entry.extra {
        raw.push_str(line);
        raw.push('\n');
    }
    raw.push_str("---\n\n");
    raw.push_str(&entry.content);
    if let Some(asset) = &m.asset {
        raw.push_str("\n\n");
        raw.push_str(&link(asset, personal)?);
    }
    raw.push('\n');
    if raw.len() as u64 > TEXT_LIMIT {
        return Err("含元数据的记忆超过 16 MiB".into());
    }
    Ok(raw)
}

pub(crate) fn parse(slug: &str, raw: &str, personal: bool) -> Result<Entry> {
    let mut title = String::new();
    let mut tags = Vec::new();
    let mut created = String::new();
    let mut updated = String::new();
    let mut project = String::new();
    let mut source = String::new();
    let mut occurred_on = String::new();
    let mut category = String::new();
    let mut kind = "note".to_string();
    let mut pinned = false;
    let mut extra = Vec::new();
    let mut asset: Option<Asset> = None;
    let mut lines = raw.trim_start_matches('\u{feff}').split_inclusive('\n');
    if lines.next().map(str::trim) != Some("---") {
        return Err("缺失记忆头部".into());
    }
    let mut closed = false;
    for line in lines.by_ref() {
        let raw_line = line.trim_end_matches(['\r', '\n']);
        if raw_line.trim() == "---" {
            closed = true;
            break;
        }
        let Some((key, value)) = raw_line.split_once(':') else {
            extra.push(raw_line.into());
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "title" => title = unquote(value),
            "tags" => tags = parse_tags(value),
            "created" => created = value.to_string(),
            "updated" => updated = value.to_string(),
            "project" => project = unquote(value),
            "source" => source = unquote(value),
            "occurred_on" => occurred_on = unquote(value),
            "type" => category = unquote(value),
            "kind" => kind = unquote(value),
            "_pinned" => pinned = value.eq_ignore_ascii_case("true"),
            "_asset" => asset = Some(serde_json::from_str(value).map_err(error)?),
            _ => extra.push(raw_line.into()),
        }
    }
    if !closed || title.trim().is_empty() {
        return Err("记忆标题或结束标志缺失".into());
    }
    let body = lines.collect::<String>();
    let mut content = body.trim();
    if let Some(a) = &asset {
        if let Some(s) = content.strip_suffix(&link(a, personal)?) {
            content = s.trim_end();
        }
    }
    let summary = summary(content);
    if !KINDS.contains(&kind.as_str()) {
        kind = "note".into();
    }
    if kind != "note" {
        category = "reference".into();
        pinned = false;
    } else if !CATEGORIES.contains(&category.as_str()) {
        category = infer(&normalize(&format!("{title} {summary}"))).to_owned();
    }
    if !valid_day(&occurred_on) {
        occurred_on = date(created.trim_matches('"'));
    }
    let meta = Meta {
        slug: slug.into(),
        title,
        tags,
        created,
        updated,
        summary,
        revision: digest(raw.as_bytes()),
        kind,
        category,
        pinned,
        project,
        occurred_on,
        source,
        asset,
        excerpt: None,
    };
    Ok(Entry {
        meta,
        content: content.to_string(),
        asset_path: None,
        extra,
    })
}
