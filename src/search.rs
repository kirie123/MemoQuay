mod rank;
pub(crate) use rank::SearchInfo;
use rank::{Document, Passage};

use crate::{document::*, error, Result, Store};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const OVERLAP: usize = 96;

pub(crate) fn chunks(body: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(body);
    std::iter::from_fn(move || {
        let s = rest.take()?;
        if let Some((end, _)) = s.char_indices().nth(960) {
            let cut = s[..end].rfind('\n').filter(|v| *v > end / 2).unwrap_or(end);
            let start = s[..cut]
                .char_indices()
                .rev()
                .nth(OVERLAP - 1)
                .map(|(i, _)| i)
                .unwrap_or(cut);
            rest = Some(&s[start..]);
            Some(&s[..cut])
        } else {
            Some(s)
        }
    })
}

fn cjk(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'|'\u{20000}'..='\u{323af}'|'\u{3040}'..='\u{30ff}'|'\u{ac00}'..='\u{d7af}')
}

pub(crate) fn tokens(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut prev = None;
    let mut word = false;
    for c in text.nfkc().flat_map(char::to_lowercase) {
        if cjk(c) {
            if word {
                result.push(' ');
                word = false;
            }
            if let Some(p) = prev {
                result.push(p);
                result.push(c);
                result.push(' ');
            }
            prev = Some(c);
        } else {
            prev = None;
            if c.is_alphanumeric() {
                result.push(c);
                word = true;
            } else if word {
                result.push(' ');
                word = false;
            }
        }
    }
    result
}

use unicode_normalization::UnicodeNormalization;

pub(crate) struct Terms {
    pub words: Vec<String>,
    pub expr: String,
    pub fragments: Vec<String>,
    pub scan: bool,
}

impl Terms {
    pub fn new(query: &str) -> Result<Self> {
        if query.chars().count() > 256 || query.contains('\0') {
            return Err("检索词不能超过 256 字或包含 NUL".into());
        }
        let normalized = normalize(query);
        let mut distinct = HashSet::new();
        let mut words: Vec<_> = normalized
            .split_whitespace()
            .filter(|s| distinct.insert(*s))
            .take(24)
            .map(str::to_owned)
            .collect();
        let mut seen = HashSet::new();
        let mut fragments: Vec<String> = tokens(query)
            .split_whitespace()
            .filter(|s| seen.insert(s.to_string()))
            .take(64)
            .map(str::to_string)
            .collect();
        // Avoid counting two adjacent grams such as 的项 + 项目 as two
        // independent reasons to retrieve a note for an unrelated long question.
        // A literal single-term search and exact full-phrase matches still work.
        const FILLERS: &[&str] = &[
            "我们", "你们", "什么", "怎么", "如何", "怎样", "这个", "那个", "一下", "可以", "应该",
            "需要", "想要", "请问", "帮我", "我想", "我的", "你的", "的", "the", "my", "our", "a",
            "an", "on", "how", "what", "to", "is", "do", "can", "i", "we", "should", "for", "and",
            "of",
        ];
        let informative = |s: &String| !s.contains('的') && !FILLERS.contains(&s.as_str());
        if fragments.iter().any(informative) {
            fragments.retain(informative);
            if words.iter().any(|s| !FILLERS.contains(&s.as_str())) {
                words.retain(|s| !FILLERS.contains(&s.as_str()));
            }
        }
        let expr = fragments
            .iter()
            .map(|s| {
                if s.starts_with(cjk) {
                    format!("\"{s}\"")
                } else {
                    format!("\"{s}\"*")
                }
            })
            .collect::<Vec<_>>()
            .join(" OR ");
        let scan = expr.is_empty() || words.iter().any(|w| tokens(w).trim().is_empty());
        Ok(Self {
            words,
            expr,
            fragments,
            scan,
        })
    }
    pub fn accepts(&self, fields: &[&str]) -> bool {
        if self.words.is_empty()
            || self
                .words
                .iter()
                .any(|w| fields.iter().any(|s| s.contains(w)))
        {
            return true;
        }
        let required = self.fragments.len().clamp(1, 2);
        self.fragments
            .iter()
            .filter(|term| fields.iter().any(|s| s.contains(term.as_str())))
            .take(required)
            .count()
            >= required
    }

    pub fn score(&self, normalized: &str) -> usize {
        self.words
            .iter()
            .filter(|w| normalized.contains(w.as_str()))
            .count()
            * 12
            + self
                .fragments
                .iter()
                .filter(|w| normalized.contains(w.as_str()))
                .count()
    }

    pub fn excerpt(&self, body: &str) -> String {
        let part = normalize(body);
        let start = self
            .words
            .iter()
            .filter_map(|s| part.find(s))
            .min()
            .or_else(|| self.fragments.iter().filter_map(|s| part.find(s)).min())
            .unwrap_or(0);
        let offset = part[..start].chars().count().saturating_sub(105);
        let slice = body.chars().skip(offset).take(410).collect::<String>();
        format!(
            "{}{}",
            if offset > 0 { "…" } else { "" },
            short(slice.trim(), 400)
        )
    }
}

#[derive(Default, Deserialize, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    #[serde(default)]
    pub query: String,
    pub tag: Option<String>,
    pub kind: Option<String>,
    pub project: Option<String>,
    pub category: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub items: Vec<Meta>,
    pub next_offset: Option<usize>,
    pub warnings: Vec<String>,
}

const FILTER: &str = "(?1='' OR d.kind=?1) AND (?2='' OR d.project=?2) AND (?3='' OR d.category=?3)
AND (?4='' OR EXISTS(SELECT 1 FROM json_each(d.meta,'$.tags') WHERE memoquay_normalize(value)=?4))";

fn parse_meta(s: String) -> Result<Meta> {
    serde_json::from_str(&s).map_err(error)
}

fn query_db(db: &Connection, q: &Query, mut details: Option<&mut SearchInfo>) -> Result<Page> {
    let terms = Terms::new(&q.query)?;
    let mut limit = q.limit.unwrap_or(25);
    let offset = q.offset.unwrap_or(0);
    if !(1..=100).contains(&limit) {
        return Err("每页应为 1 到 100 条".into());
    }
    if q.kind.as_deref().is_some_and(|v| !KINDS.contains(&v))
        || q.category
            .as_deref()
            .is_some_and(|v| !CATEGORIES.contains(&v))
    {
        return Err("未知文件类型或知识类别".into());
    }
    let kind = q.kind.as_deref().unwrap_or_default();
    let project = normalize(q.project.as_deref().unwrap_or_default().trim());
    let tag = normalize(q.tag.as_deref().unwrap_or_default().trim());
    let category = q.category.as_deref().unwrap_or_default();
    let mut items = Vec::new();
    if terms.words.is_empty() {
        let brief = details.as_ref().is_some_and(|info| info.brief);
        let sql = if brief {
            if project.is_empty() {
                return Err("项目概览需要明确的 project 标识".into());
            }
            if (!kind.is_empty() && kind != "note") || category == "reference" {
                return Err("项目概览仅包含项目笔记，参考资料请用普通列表".into());
            }
            // An edit to an old event must not eclipse a later decision.
            format!(
                "WITH scoped AS (
                SELECT d.meta, d.category, COUNT(*) OVER(PARTITION BY d.category) AS total,
                    ROW_NUMBER() OVER(
                    PARTITION BY d.category
                    ORDER BY json_extract(d.meta,'$.occurredOn') DESC, d.updated DESC, d.slug
                ) AS position
                FROM docs d WHERE {FILTER} AND d.kind='note' AND d.category<>'reference'
            ) SELECT meta, total FROM scoped WHERE position=1
              ORDER BY CASE category WHEN 'project' THEN 0 WHEN 'decision' THEN 1
              WHEN 'outcome' THEN 2 WHEN 'plan' THEN 3 WHEN 'lesson' THEN 4
              WHEN 'preference' THEN 5 ELSE 6 END,category LIMIT ?5 OFFSET ?6"
            )
        } else {
            format!("SELECT d.meta FROM docs d WHERE {FILTER} ORDER BY d.pinned DESC,d.updated DESC,d.slug LIMIT ?5 OFFSET ?6")
        };
        let mut stmt = db.prepare(&sql).map_err(error)?;
        for row in stmt
            .query_map(
                params![kind, project, category, tag, limit + 1, offset],
                |r| Ok((r.get(0)?, if brief { r.get::<_, usize>(1)? } else { 0 })),
            )
            .map_err(error)?
        {
            let (raw, total) = row.map_err(error)?;
            if let Some(info) = details.as_mut().filter(|_| brief) {
                info.category_counts.push(total);
            }
            items.push(parse_meta(raw)?);
        }
    } else {
        let sub = if terms.scan {
            "FROM parts p JOIN docs d ON d.slug=p.slug WHERE ?5 IS NOT NULL"
        } else {
            "FROM terms JOIN parts p ON p.id=terms.rowid JOIN docs d ON d.slug=p.slug WHERE terms MATCH ?5"
        };
        let rank = if terms.scan {
            "0.0"
        } else {
            "bm25(terms,8,5,1)"
        };
        let sql = format!("SELECT d.meta,p.body,p.id,{rank} AS relevance {sub} AND {FILTER}");
        let mut stmt = db.prepare(&sql).map_err(error)?;
        let mut rows = stmt
            .query(params![kind, project, category, tag, terms.expr])
            .map_err(error)?;
        let mut best = std::collections::HashMap::<String, Document>::new();
        while let Some(row) = rows.next().map_err(error)? {
            let meta = parse_meta(row.get(0).map_err(error)?)?;
            let body: String = row.get(1).map_err(error)?;
            let rank: f64 = row.get(3).map_err(error)?;
            let title = normalize(&meta.title);
            let tags = normalize(&format!(
                "{} {} {} {} {}",
                meta.tags.join(" "),
                meta.project,
                meta.source,
                meta.asset
                    .as_ref()
                    .map(|v| v.filename.as_str())
                    .unwrap_or_default(),
                meta.category
            ));
            let b = normalize(&body);
            if !terms.accepts(&[&title, &tags, &b]) {
                continue;
            }
            let actual = terms.score(&b);
            // A complete tag embedded in a longer CJK question is a stronger
            // cue than incidental title bigrams. Count this bonus once per note.
            let alias = meta.tags.iter().any(|tag| {
                let tag = normalize(tag);
                tag.chars().take(2).count() == 2
                    && tag.chars().any(cjk)
                    && terms
                        .words
                        .iter()
                        .any(|w| w.len() > tag.len() && w.contains(&tag))
            });
            let score = terms.score(&title) * 5
                + terms.score(&tags) * 3
                + actual
                + if alias { 8 } else { 0 };
            if score == 0 {
                continue;
            }
            let passage = Passage {
                id: row.get(2).map_err(error)?,
                terms: terms.coverage(&[&title, &tags, &b]),
                score,
                rank,
            };
            best.entry(meta.slug)
                .and_modify(|doc| doc.add(passage, details.is_some()))
                .or_insert_with(|| Document::new(passage, meta.updated));
        }
        let mut sorted = best.into_iter().collect::<Vec<_>>();
        rank::order(&mut sorted, details.as_deref_mut(), &terms);
        if let Some(info) = details.as_mut() {
            info.prepare_labels(&q.query);
            limit = rank::page_limit(&sorted, offset, limit);
        }
        let mut selected = db
            .prepare(
                "SELECT d.meta,p.body,p.seq FROM parts p JOIN docs d ON d.slug=p.slug WHERE p.id=?",
            )
            .map_err(error)?;
        for (_, doc) in sorted.into_iter().skip(offset).take(limit + 1) {
            let (raw, body, seq): (String, String, usize) = selected
                .query_row([doc.id()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(error)?;
            let mut meta = parse_meta(raw)?;
            if let Some(info) = details.as_mut().filter(|_| items.len() < limit) {
                info.hits.push(doc.hit(db, &meta.slug, seq)?);
            }
            meta.excerpt = Some(terms.excerpt(&body));
            items.push(meta);
        }
    }
    // Only an unfiltered first page can disclose the global index state.
    // A scoped miss must not reveal whether other projects exist.
    if items.is_empty()
        && offset == 0
        && [kind, &project, category, &tag]
            .iter()
            .all(|s| s.is_empty())
    {
        if let Some(info) = details {
            info.empty_index = db
                .query_row("SELECT NOT EXISTS(SELECT 1 FROM docs)", [], |r| r.get(0))
                .map_err(error)?;
        }
    }
    let next_offset = (items.len() > limit).then(|| offset.saturating_add(limit));
    items.truncate(limit);
    Ok(Page {
        items,
        next_offset,
        warnings: vec![],
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub index: String,
    pub warnings: Vec<String>,
    pub has_history: bool,
}

impl Store {
    pub fn query(&self, query: &Query) -> Result<Page> {
        self.query_passages(query, None)
    }

    pub(crate) fn query_passages(
        &self,
        query: &Query,
        details: Option<&mut SearchInfo>,
    ) -> Result<Page> {
        let _lock = self.lock()?;
        let mut db = self.db()?;
        let warnings = self.refresh(&mut db, false)?;
        let mut page = query_db(&db, query, details)?;
        page.warnings = warnings;
        Ok(page)
    }

    pub fn context(&self, query: &str, history: bool) -> Result<Context> {
        let _lock = self.lock()?;
        let mut db = self.db()?;
        let warnings = self.refresh(&mut db, false)?;
        // Reserve space for on-topic evidence even if many notes are pinned.
        // With a query, never fill unused slots with unrelated recent notes.
        let browsing = query.trim().is_empty();
        let sql = if browsing {
            "SELECT meta FROM docs WHERE kind='note' AND category<>'reference' ORDER BY pinned DESC, CASE category WHEN 'preference' THEN 0 WHEN 'decision' THEN 1 WHEN 'lesson' THEN 2 ELSE 3 END, updated DESC,slug LIMIT 4"
        } else {
            "SELECT meta FROM docs WHERE kind='note' AND category<>'reference' AND pinned=1 ORDER BY updated DESC,slug LIMIT 2"
        };
        let mut stmt = db.prepare(sql).map_err(error)?;
        let mut notes = stmt
            .query_map([], |r| r.get(0))
            .map_err(error)?
            .map(|v| parse_meta(v.map_err(error)?))
            .collect::<Result<Vec<_>>>()?;
        if !browsing {
            let matches = query_db(
                &db,
                &Query {
                    query: query.chars().take(120).collect(),
                    kind: Some("note".into()),
                    limit: Some(8),
                    ..Default::default()
                },
                None,
            )?;
            notes.extend(
                matches
                    .items
                    .into_iter()
                    .filter(|m| m.category != "reference"),
            );
        }
        let mut seen = HashSet::new();
        let mut index = String::new();
        for m in notes
            .into_iter()
            .filter(|m| seen.insert(m.slug.clone()))
            .take(4)
        {
            let title = if m.slug == m.title { "" } else { &m.title };
            let line = format!(
                "- {}{} [{} {}] {} — {}",
                if m.pinned { "★ " } else { "" },
                m.slug,
                m.category,
                short(&m.project, 24),
                short(title, 40),
                m.excerpt.as_ref().unwrap_or(&m.summary)
            );
            let line = short(
                &crate::history::redact(&line)
                    .chars()
                    .map(|c| match c {
                        '<' => '＜',
                        '>' => '＞',
                        c if c.is_control() => ' ',
                        _ => c,
                    })
                    .collect::<String>(),
                178,
            );
            index.push_str(&line);
            index.push('\n');
        }
        Ok(Context {
            index,
            warnings,
            has_history: history && self.history_enabled()?,
        })
    }
}
