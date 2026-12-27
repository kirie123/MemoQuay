mod annual;
mod publish;
mod timeline;

use annual::annual;

use crate::{
    document::{digest, normalize, short, slugify, Meta, CATEGORIES},
    error,
    history::redact,
    Result, Store,
};
use rusqlite::Connection;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

type Pages = BTreeMap<String, String>;
type Groups<'a> = BTreeMap<String, Vec<&'a Card>>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub directory: Option<PathBuf>,
    pub page: String,
    pub markdown: String,
    pub pages: Vec<String>,
    pub warnings: Vec<String>,
}

struct Card {
    day: String,
    title: String,
    summary: String,
    project: String,
    topics: Vec<String>,
    kind: String,
    category: String,
    slug: String,
    pinned: bool,
    history: bool,
    turns: usize,
}

fn label(s: &str) -> &'static str {
    match s {
        "preference" => "个人偏好",
        "decision" => "关键决定",
        "outcome" => "记录的成果",
        "lesson" => "经验与教训",
        "plan" => "目标与计划",
        "project" => "项目进展",
        "reference" => "阅读与素材",
        "history" => "会话线索",
        "activity" => "会话概览",
        _ => "事实与背景",
    }
}

fn clean(s: &str, max: usize) -> String {
    short(
        &redact(&s.split_whitespace().collect::<Vec<_>>().join(" ")),
        max,
    )
    .replace('[', "［")
    .replace(']', "］")
    .replace('<', "＜")
    .replace('>', "＞")
    .replace('|', "｜")
    .replace('*', "＊")
    .replace('\x60', "｀")
}

fn topics(tags: &[String], text: &str) -> Vec<String> {
    let mut output: BTreeSet<String> = tags
        .iter()
        .filter(|v| !v.is_empty() && !CATEGORIES.contains(&v.as_str()))
        .map(|v| clean(v, 48))
        .take(10)
        .collect();
    let n = normalize(text);
    for (name, keywords) in [
        (
            "技术与工程",
            &[
                "架构",
                "编程",
                "代码",
                "引擎",
                "开发",
                "算法",
                "数据库",
                "部署",
                "技术",
                "程序",
                "模型",
                "agent",
                "智能体",
                "rust",
                "python",
            ][..],
        ),
        (
            "学习与研究",
            &[
                "学习",
                "数学",
                "研究",
                "论文",
                "学习笔记",
                "推导",
                "读书",
                "实验",
                "课程",
            ],
        ),
        (
            "工作与协作",
            &[
                "团队", "同事", "工作", "岗位", "求职", "面试", "会议", "协作", "交付",
            ],
        ),
        (
            "商业与客户",
            &[
                "创业", "销售", "产品", "报价", "收入", "商机", "客户", "市场", "营销", "合同",
                "付费", "crm",
            ],
        ),
        (
            "内容与创作",
            &[
                "公众号",
                "创作",
                "视频",
                "文案",
                "脚本",
                "图片",
                "设计",
                "写作",
                "拍摄",
            ],
        ),
        (
            "生活与健康",
            &[
                "家人", "运动", "旅行", "健康", "生活", "健身", "睡眠", "家里",
            ],
        ),
    ] {
        if keywords.iter().any(|k| n.contains(k)) {
            output.insert(name.to_string());
        }
    }
    if output.is_empty() {
        output.insert("待整理".into());
    }
    output.into_iter().collect()
}

fn page_name(group: &str, name: &str) -> String {
    let stem = slugify(name).chars().take(28).collect::<String>();
    if stem == name {
        format!("{group}/{stem}.md")
    } else {
        format!("{group}/{stem}~{}.md", &digest(name.as_bytes())[..10])
    }
}

fn source_name(slug: &str) -> String {
    let mut target = String::new();
    for c in slug.chars() {
        if c.is_ascii() && !c.is_ascii_alphanumeric() && !"-_.".contains(c) {
            target.push_str(&format!("%{:02X}", c as u8));
        } else {
            target.push(c);
        }
    }
    target
}

impl Card {
    fn personal(&self) -> bool {
        !self.history && self.kind == "note" && self.category != "reference"
    }

    fn evidence(&self, level: usize) -> String {
        let day = if self.day.is_empty() {
            "日期待补"
        } else {
            &self.day
        };
        if self.history {
            return format!(
                "- {day} · {} · {}（{}，{}）\n",
                self.project, self.summary, self.title, self.slug
            );
        }
        let extra = if self.title == self.summary || self.summary.is_empty() {
            String::new()
        } else {
            format!(" · {}", self.summary)
        };
        format!(
            "- {day} · [{}]({}{}.md){}{}\n",
            self.title,
            "../".repeat(level + 1),
            source_name(&self.slug),
            extra,
            if self.pinned { " · 置顶" } else { "" }
        )
    }
}

fn groups<'a>(cards: &[&'a Card], f: impl Fn(&'a Card) -> &'a str) -> Groups<'a> {
    let mut map = Groups::new();
    for &c in cards {
        let key = f(c);
        if !key.is_empty() {
            map.entry(key.into()).or_default().push(c);
        }
    }
    map
}

fn order<'a>(groups: &'a Groups) -> Vec<(&'a String, usize)> {
    let mut list = groups.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    list
}

fn section(
    out: &mut String,
    heading: &str,
    cards: impl Iterator<Item = impl AsRef<Card>>,
    cap: usize,
    level: usize,
) {
    let mut more = 0;
    for (i, c) in cards.enumerate() {
        if i == 0 {
            out.push_str(&format!("\n## {heading}\n\n"));
        }
        if i < cap {
            out.push_str(&c.as_ref().evidence(level));
        } else {
            more += 1;
        }
    }
    if more > 0 {
        out.push_str(&format!("\n另有 {more} 条，请按月份或主题查看。\n"));
    }
}

impl AsRef<Card> for Card {
    fn as_ref(&self) -> &Card {
        self
    }
}

fn breakdown(out: &mut String, cards: &[&Card], cap: usize) {
    for kind in [
        "outcome",
        "decision",
        "project",
        "lesson",
        "plan",
        "preference",
        "fact",
        "reference",
        "activity",
        "history",
    ] {
        section(
            out,
            label(kind),
            cards.iter().copied().filter(|c| c.category == kind),
            cap,
            1,
        );
    }
}

fn grouped_page(title: &str, cards: &[&Card]) -> String {
    let mut out = format!("# {title}\n\n[返回知识库](../README.md)\n");
    if let Some(recent) = cards.iter().find(|c| c.personal()) {
        out.push_str("\n最近一条个人记录\n\n");
        out.push_str(&recent.evidence(1));
    }
    let mut related = BTreeSet::new();
    for c in cards {
        for t in &c.topics {
            if t != title && t != "待整理" {
                related.insert(t);
            }
        }
    }
    if !related.is_empty() {
        out.push_str("\n关联主题  ");
        for t in related.iter().take(10) {
            out.push_str(&format!("[{t}](../{})  ", page_name("主题", t)));
        }
        out.push('\n');
    }
    breakdown(&mut out, cards, usize::MAX);
    out
}

fn profile(all: &[&Card]) -> String {
    let mut out=String::from("# 个人档案\n\n[返回知识库](README.md)\n\n这里按发生日期整理个人记录，旧偏好和计划可能已改变。若信息冲突，请打开原文核对。会话摘录与阅读资料单独存放。\n");
    let notes = all
        .iter()
        .copied()
        .filter(|c| c.personal())
        .collect::<Vec<_>>();
    if notes.is_empty() {
        out.push_str("\n还没有明确保存的个人记录。\n");
        return out;
    }
    section(
        &mut out,
        "我想优先记住的事",
        notes.iter().copied().filter(|c| c.pinned),
        10,
        0,
    );
    for cat in [
        "preference",
        "plan",
        "decision",
        "lesson",
        "outcome",
        "fact",
        "project",
    ] {
        section(
            &mut out,
            label(cat),
            notes.iter().copied().filter(|c| c.category == cat),
            10,
            0,
        );
    }
    out
}

fn render(cards: &[Card]) -> Pages {
    let all = cards.iter().collect::<Vec<_>>();
    let projects = groups(&all, |c| &c.project);
    let months = groups(&all, |c| c.day.get(..7).unwrap_or(""));
    let years = groups(&all, |c| c.day.get(..4).unwrap_or(""));
    let categories = groups(&all, |c| label(&c.category));
    let mut subjects = Groups::new();
    for c in cards {
        for t in &c.topics {
            subjects.entry(t.clone()).or_default().push(c);
        }
    }
    let mut pages = Pages::new();
    pages.insert("个人档案.md".into(), profile(&all));
    let mut index=String::from("# 个人知识库\n\n[个人档案](个人档案.md)\n\n可按项目、主题和月份回看记录。点击标题核对原文并修正分类、日期。会话线索只摘录用户消息，使用 memory_history 的 around 和消息标识可回查上下文。\n");
    if !years.is_empty() {
        index.push_str("\n## 年度回顾\n\n");
    }
    for (year, list) in years.iter().rev() {
        let name = format!("年度/{year}.md");
        index.push_str(&format!("- [{year} 年度回顾]({name})\n"));
        pages.insert(name, annual(year, list));
    }
    section(
        &mut index,
        "我的偏好",
        all.iter().copied().filter(|c| c.category == "preference"),
        8,
        0,
    );
    section(
        &mut index,
        "近期决定",
        all.iter().copied().filter(|c| c.category == "decision"),
        5,
        0,
    );
    for (group, items) in [
        ("项目", &projects),
        ("主题", &subjects),
        ("分类", &categories),
    ] {
        if items.is_empty() {
            continue;
        }
        index.push_str(&format!("\n## {group}\n\n"));
        for (k, n) in order(items) {
            let name = page_name(group, k);
            index.push_str(&format!("- [{k}]({name}) · {n}\n"));
            pages.insert(name, grouped_page(k, &items[k]));
        }
    }
    if !months.is_empty() {
        index.push_str("\n## 月份\n\n");
    }
    for (m, list) in months.iter().rev() {
        let name = format!("月份/{m}.md");
        index.push_str(&format!("[{m}]({name})  "));
        pages.insert(name, grouped_page(m, list));
    }
    index.push('\n');
    pages.insert("README.md".into(), index);
    pages
}

impl Store {
    fn pages(&self, db: &Connection, history: bool) -> Result<Pages> {
        let mut cards = Vec::new();
        let mut stmt = db
            .prepare("SELECT meta FROM docs ORDER BY updated DESC,slug")
            .map_err(error)?;
        for row in stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(error)?
        {
            let m: Meta = serde_json::from_str(&row.map_err(error)?).map_err(error)?;
            let category = if m.kind != "note" {
                "reference".into()
            } else {
                m.category
            };
            cards.push(Card {
                day: m.occurred_on,
                title: clean(&m.title, 100),
                summary: clean(&m.summary, 150),
                project: clean(&m.project, 80),
                topics: topics(&m.tags, &format!("{} {} {}", m.project, m.title, m.summary)),
                category,
                slug: m.slug,
                pinned: m.pinned,
                kind: m.kind,
                history: false,
                turns: 0,
            });
        }
        if history {
            timeline::append(self, &mut cards)?;
        }
        cards.sort_by(|a, b| b.day.cmp(&a.day).then(a.history.cmp(&b.history)));
        Ok(render(&cards))
    }

    pub(crate) fn publish_or_warn(&self, db: &Connection) -> Vec<String> {
        self.pages(db, true)
            .and_then(|pages| publish::write(&self.root, &pages))
            .unwrap_or_else(|e| vec![format!("知识库未更新，请重新整理：{e}")])
    }

    pub fn library(&self, page: &str, history: bool, write: bool) -> Result<Library> {
        self.available()?;
        let mut warnings = Vec::new();
        let mut changed = false;
        if history && self.history_enabled()? {
            let (report, modified) = self.update_sources(None, None)?;
            warnings.extend(report.warnings);
            changed = modified;
        }
        let _lock = self.lock()?;
        let mut db = self.db()?;
        warnings.extend(self.refresh(&mut db, false)?);
        let pages = self.pages(&db, history)?;
        let directory = if write || changed {
            warnings.extend(publish::write(&self.root, &pages)?);
            Some(self.root.join("个人知识库"))
        } else {
            None
        };
        let page = if page.is_empty() { "README.md" } else { page };
        let markdown = if let Some(v) = pages.get(page) {
            v.clone()
        } else if let Some(y) = page
            .strip_prefix("年度/")
            .and_then(|v| v.strip_suffix(".md"))
            .filter(|v| v.len() == 4 && v.bytes().all(|b| b.is_ascii_digit()))
        {
            annual(y, &[])
        } else {
            return Err("未找到知识库页面，请从目录重新选择".into());
        };
        Ok(Library {
            directory,
            page: page.into(),
            markdown,
            pages: pages.into_keys().collect(),
            warnings,
        })
    }
}
