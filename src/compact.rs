//! Bounded previews for MCP clients. All cursors address the original data.
use crate::{history::redact, search::SearchInfo, short, Page, Result, Store};
use serde_json::{json, Value};

pub(crate) const DEFAULT_ITEMS: usize = 4;
pub(crate) const MAX_ITEMS: usize = 8;
pub(crate) const DEFAULT_TEXT: usize = 1200;
pub(crate) const MAX_TEXT: usize = 2400;
pub(crate) const DIRECTORY_ITEMS: usize = 12;
const CARDS_BYTES: usize = 4096;

pub(crate) fn warnings(value: &mut Value, warnings: Vec<String>) {
    if !warnings.is_empty() {
        value["warningCount"] = json!(warnings.len());
        value["warnings"] = json!(warnings
            .iter()
            .take(2)
            .map(|w| preview(w, 144))
            .collect::<Vec<_>>());
    }
}

fn preview(s: &str, limit: usize) -> String {
    let text = redact(s);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    short(&text, limit)
}

pub(crate) fn cards(page: Page, info: &SearchInfo, offset: usize) -> Value {
    let mut items = Vec::with_capacity(page.items.len());
    let mut remaining = CARDS_BYTES;
    let mut next = page.next_offset;
    for (i, meta) in page.items.into_iter().enumerate() {
        let mut item = json!({
            "slug": meta.slug,
            "kind": meta.kind,
            "category": meta.category,
        });
        if meta.title != meta.slug {
            item["title"] = json!(preview(&meta.title, 72));
        }
        if !meta.project.is_empty() {
            item["project"] = json!(preview(&meta.project, 48));
        }
        if !meta.occurred_on.is_empty() {
            item["occurredOn"] = json!(meta.occurred_on);
        }
        if meta.pinned {
            item["pinned"] = json!(true);
        }
        if let Some(total) = info.category_counts.get(i).filter(|n| **n > 1) {
            item["categoryTotal"] = json!(total);
        }
        if let Some(fragment) = meta.excerpt {
            item["excerpt"] = json!(preview(&fragment, 180));
        } else {
            item["summary"] = json!(preview(&meta.summary, 100));
        }
        if let Some(hit) = info.hits.get(i) {
            if hit.offset > 0 {
                item["readOffset"] = json!(hit.offset);
            }
            if !info.words.is_empty() {
                item["matchedTerms"] = json!(info.names(hit.terms));
                if !hit.other.is_empty() {
                    item["otherPassages"] = json!(hit
                        .other
                        .iter()
                        .map(|&(offset, mask)| {
                            json!({"readOffset":offset,"matchedTerms":info.names(mask)})
                        })
                        .collect::<Vec<_>>());
                }
            }
        }
        let size = item.to_string().len() + 1;
        if size > remaining && !items.is_empty() {
            next = Some(offset + i);
            break;
        }
        remaining = remaining.saturating_sub(size);
        items.push(item);
    }
    let mut result = json!({"items":items,"nextOffset":next});
    let empty = info.empty_index && page.warnings.is_empty();
    if empty {
        result["emptyIndex"] = json!(true);
        result["hint"] =
            json!("当前笔记索引为空，换词检索或浏览笔记没有更多结果。请核对本次提供的材料。");
    }
    if info.brief {
        result["brief"] = json!(true);
        if offset == 0 && result["items"].as_array().is_some_and(Vec::is_empty) {
            result["hint"] =
                json!("未找到符合条件的项目笔记。核对项目名和当前文件，不能据此断言没有进展。");
        }
    }
    if !info.words.is_empty() {
        let mut coverage = json!({"termCount":info.words.len(),"bestInOneNote":info.best_count});
        let absent = info.names(!info.available);
        if !absent.is_empty() {
            coverage["missingTerms"] = json!(absent);
        }
        if !empty && info.best_count < info.words.len() {
            coverage["hint"] = json!("没有单条覆盖所有词。仅作线索，按项目或具体术语核对。");
        }
        result["coverage"] = coverage;
    }
    warnings(&mut result, page.warnings);
    result
}

// An exact, unique replacement lets an agent revise a long note after reading
// one passage. Store::save checks the revision again under its write lock.
pub(crate) fn patch(store: &Store, args: &mut Value, original: &str) -> Result<()> {
    let slug = args["slug"].as_str().ok_or("局部修改需要 slug")?;
    let revision = args["revision"].as_str().ok_or("局部修改需要 revision")?;
    let replacement = args["content"].as_str().ok_or("局部修改需要 content")?;
    if original.trim().is_empty() || replacement.trim().is_empty() {
        return Err("局部修改需要非空原文和替换文字".into());
    }
    let note = store.read(slug)?;
    if note.meta.revision != revision {
        return Err("记忆已更改，请重新读取并携带当前 revision".into());
    }
    let (left, right) = note
        .content
        .split_once(original)
        .ok_or("未找到待替换的原文，请重新读取")?;
    // Include overlapping matches such as 'aa' in 'aaa'.
    if note.content[left.len() + original.chars().next().unwrap().len_utf8()..].contains(original) {
        return Err("待替换的原文不唯一，请增加前后文".into());
    }
    let updated = format!("{left}{replacement}{right}");
    if args.get("title").is_none() {
        args["title"] = json!(note.meta.title);
    }
    args["content"] = Value::String(updated);
    Ok(())
}

pub(crate) fn header(meta: &crate::Meta, offset: usize) -> Value {
    let mut v = json!({"slug":meta.slug,"revision":meta.revision,"offset":offset,
                      "kind":meta.kind,"category":meta.category});
    if offset == 0 {
        v["title"] = json!(short(&meta.title, 300));
        if !meta.project.is_empty() {
            v["project"] = json!(short(&meta.project, 120));
        }
        if !meta.occurred_on.is_empty() {
            v["occurredOn"] = json!(meta.occurred_on);
        }
        if !meta.source.is_empty() {
            v["source"] = json!(short(&meta.source, 2048));
        }
        if !meta.tags.is_empty() {
            v["tags"] = json!(meta
                .tags
                .iter()
                .take(8)
                .map(|t| short(t, 48))
                .collect::<Vec<_>>());
            if meta.tags.len() > 8 {
                v["tagCount"] = json!(meta.tags.len());
            }
        }
    }
    v
}

pub(crate) fn receipt(change: crate::Change) -> Value {
    let mut result = json!({"slug":change.meta.slug,"revision":change.meta.revision});
    warnings(&mut result, change.warnings);
    result
}

pub(crate) fn history(store: &Store, mut args: Value) -> Result<Value> {
    let start = args
        .as_object_mut()
        .and_then(|o| o.remove("textOffset"))
        .map(serde_json::from_value::<usize>)
        .transpose()
        .map_err(crate::error)?;
    let mut q: crate::HistoryQuery = serde_json::from_value(args).map_err(crate::error)?;
    let single = q.around.is_some() && q.limit == Some(1);
    if start.is_some() && !single {
        return Err("textOffset 需配合 around 和 limit=1 使用".into());
    }
    let limit = q.limit.unwrap_or(DEFAULT_ITEMS);
    if !(1..=50).contains(&limit) {
        return Err("每页应为 1 到 50 条".into());
    }
    q.limit = Some(limit.min(MAX_ITEMS));
    let page = store.history_page(&q)?;
    let mut items = Vec::with_capacity(page.items.len());
    let mut next_text = None;
    for m in page.items {
        let (text, excerpt) = if single {
            let pos = start.unwrap_or(0);
            let mut chars = m.text.chars().skip(pos);
            let part: String = chars.by_ref().take(DEFAULT_TEXT).collect();
            if chars.next().is_some() {
                next_text = Some(pos.saturating_add(DEFAULT_TEXT));
            }
            (part, pos != 0 || next_text.is_some())
        } else {
            let part = short(&m.text, 180);
            let excerpt = m.excerpt || part != m.text;
            (part, excerpt)
        };
        items.push(
            json!({"id":m.id,"provider":m.provider,"role":m.role,"project":preview(&m.project,80),
                          "timestamp":short(&m.timestamp,40),"text":text,"excerpt":excerpt}),
        );
    }
    let mut result = json!({"items":items, "nextOffset":page.next_offset});
    if single {
        result["nextTextOffset"] = json!(next_text);
    }
    warnings(&mut result, page.warnings);
    Ok(result)
}
