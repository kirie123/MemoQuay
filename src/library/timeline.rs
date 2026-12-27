use super::{clean, topics, Card};
use crate::{
    document::{date, digest, normalize},
    error,
    history::key,
    Result, Store,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Default)]
struct Month {
    turns: usize,
    sessions: HashSet<String>,
    days: HashSet<String>,
    providers: BTreeSet<String>,
    topics: BTreeMap<String, usize>,
    quotes: HashMap<String, usize>,
    latest: String,
}

fn label(category: &str) -> &'static str {
    match category {
        "preference" => "提及偏好",
        "decision" => "提及选择",
        "outcome" => "提及结果，待核实",
        "lesson" => "提及经验",
        "plan" => "提及意向",
        _ => "待确认",
    }
}

fn basename(project: &str) -> String {
    let text = project
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default();
    if text.is_empty() {
        "根目录".to_string()
    } else {
        clean(text, 80)
    }
}

fn project_names(store: &rusqlite::Connection) -> Result<HashMap<String, String>> {
    let mut stmt = store
        .prepare("SELECT DISTINCT project FROM messages WHERE role='user' ORDER BY project")
        .map_err(error)?;
    let mut sets = BTreeMap::<String, BTreeMap<String, String>>::new();
    for row in stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(error)?
    {
        let path = row.map_err(error)?;
        let name = basename(&path);
        sets.entry(normalize(&name))
            .or_default()
            .entry(key(&path))
            .or_insert(name);
    }
    let mut names = HashMap::new();
    for group in sets.into_values() {
        let suffix = group.len() > 1;
        for (p, name) in group {
            let unique = if suffix {
                format!("{name} · {}", &digest(p.as_bytes())[..8])
            } else {
                name
            };
            names.insert(p, unique);
        }
    }
    Ok(names)
}

pub(super) fn append(store: &Store, cards: &mut Vec<Card>) -> Result<()> {
    if !store.history_enabled()? {
        return Ok(());
    }
    let db = store.history_db()?;
    let names = project_names(&db)?;
    let mut stmt = db
        .prepare(
            "SELECT f.handle,m.line,m.project,s.provider,m.timestamp,substr(m.body,1,500),m.category
        FROM messages m JOIN files f ON m.file=f.id JOIN sources s ON f.source=s.id
        WHERE m.role='user' ORDER BY m.timestamp DESC,m.id DESC",
        )
        .map_err(error)?;
    let mut rows = stmt.query([]).map_err(error)?;
    let mut months = BTreeMap::<(String, String), Month>::new();
    let mut seen = HashSet::new();
    while let Some(row) = rows.next().map_err(error)? {
        let file: String = row.get(0).map_err(error)?;
        let line: usize = row.get(1).map_err(error)?;
        let id = format!("{file}:{line}");
        let path: String = row.get(2).map_err(error)?;
        let project = names
            .get(&key(&path))
            .cloned()
            .unwrap_or_else(|| basename(&path));
        let provider: String = row.get(3).map_err(error)?;
        let timestamp: String = row.get(4).map_err(error)?;
        let day = date(&timestamp);
        let month = day.get(..7).unwrap_or_default();
        let text: String = row.get(5).map_err(error)?;
        let category: String = row.get(6).map_err(error)?;
        let m = months
            .entry((project.clone(), month.to_string()))
            .or_default();
        if m.turns == 0 {
            m.latest = id.clone();
        }
        m.turns += 1;
        let first = m.sessions.insert(file);
        m.providers.insert(provider.clone());
        if !day.is_empty() {
            m.days.insert(day.clone());
        }
        if first || m.turns <= 80 || category != "fact" {
            for name in topics(&[], &text) {
                if name != "待整理" {
                    *m.topics.entry(name).or_default() += 1;
                }
            }
        }
        if category == "fact" || m.quotes.get(&category).is_some_and(|&n| n >= 3) {
            continue;
        }
        let normalized = normalize(&text)
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>();
        if normalized.chars().count() < 5
            || !seen.insert((
                project.clone(),
                day.get(..4).unwrap_or("").to_string(),
                normalized,
            ))
        {
            continue;
        }
        *m.quotes.entry(category.clone()).or_default() += 1;
        cards.push(Card {
            day,
            project,
            title: format!("{provider} · {}", label(&category)),
            summary: clean(&text, 200),
            topics: topics(&[], &text),
            slug: id,
            pinned: false,
            kind: "session".into(),
            category: "history".into(),
            history: true,
            turns: 0,
        });
    }
    for ((project, day), m) in months {
        let mut freq = m.topics.into_iter().collect::<Vec<_>>();
        freq.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut topics = freq.into_iter().take(3).map(|v| v.0).collect::<Vec<_>>();
        let themes = if topics.is_empty() {
            topics.push("待整理".into());
            String::new()
        } else {
            format!("，涉及{}", topics.join("、"))
        };
        let active = if m.days.is_empty() {
            String::new()
        } else {
            format!("，分布在 {} 天", m.days.len())
        };
        let title = m.providers.into_iter().collect::<Vec<_>>().join(" / ");
        cards.push(Card {
            day,
            project,
            title,
            topics,
            slug: m.latest,
            summary: format!(
                "{} 段会话，{} 条用户发言{active}{themes}",
                m.sessions.len(),
                m.turns
            ),
            category: "activity".into(),
            kind: "session".into(),
            pinned: false,
            history: true,
            turns: m.turns,
        });
    }
    Ok(())
}
