use super::{groups, label, order, page_name, section, Card, Groups};
use std::collections::{BTreeMap, BTreeSet, HashSet};

fn months(cards: &[&Card]) -> usize {
    cards
        .iter()
        .filter_map(|c| c.day.get(..7))
        .collect::<HashSet<_>>()
        .len()
}

fn directions(out: &mut String, personal: &[&Card]) {
    let mut subjects = Groups::new();
    for c in personal {
        for t in &c.topics {
            if t != "待整理" {
                subjects.entry(t.clone()).or_default().push(c);
            }
        }
    }
    if subjects.is_empty() {
        return;
    }
    out.push_str("\n## 主要方向\n\n");
    for (name, n) in order(&subjects).into_iter().take(6) {
        let group = &subjects[name];
        let linked = group
            .iter()
            .filter(|c| !c.project.is_empty())
            .map(|c| c.project.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(4)
            .collect::<Vec<_>>();
        let projects = if linked.len() > 1 {
            format!("，联系到{}", linked.join("、"))
        } else {
            String::new()
        };
        out.push_str(&format!(
            "- [{name}](../{}) · {n} 条个人记录，涉及 {} 个月{projects}\n",
            page_name("主题", name),
            months(group)
        ));
    }
}

fn threads(out: &mut String, personal: &[&Card]) {
    let projects = groups(personal, |c| &c.project);
    if projects.is_empty() {
        return;
    }
    out.push_str("\n## 项目脉络\n");
    for (name, n) in order(&projects).into_iter().take(12) {
        let group = &projects[name];
        out.push_str(&format!(
            "\n### [{name}](../{})\n\n",
            page_name("项目", name)
        ));
        let earliest = group[n - 1];
        let current = group[0];
        let result = group.iter().copied().find(|c| c.category == "outcome");
        let decided = group.iter().copied().find(|c| c.category == "decision");
        let plan = group.iter().copied().find(|c| c.category == "plan");
        let mut chosen = BTreeMap::new();
        for item in [Some(earliest), decided, result, plan, Some(current)]
            .into_iter()
            .flatten()
        {
            chosen.insert((&item.day, &item.slug), item);
        }
        for c in chosen.into_values() {
            out.push_str(&format!(
                "- {} · {}",
                label(&c.category),
                c.evidence(1).trim_start_matches("- ")
            ));
        }
        if let Some(goal) = plan {
            if result.is_none_or(|c| c.day < goal.day) {
                out.push_str(
                    "\n这项计划之后，本年没有新的成果记录。可补充进展或说明计划如何调整。\n",
                );
            } else {
                out.push_str("\n项目同时有计划和成果记录，需核对两者是否对应。\n");
            }
        }
    }
}

fn connections(out: &mut String, cards: &[&Card]) {
    let mut themes = Groups::new();
    for c in cards
        .iter()
        .copied()
        .filter(|c| c.category == "lesson" && !c.project.is_empty())
    {
        for t in &c.topics {
            if t != "待整理" {
                themes.entry(t.clone()).or_default().push(c);
            }
        }
    }
    let mut pairs = HashSet::new();
    for (topic, items) in themes {
        let recent = items[0];
        let Some(earlier) = items.iter().copied().find(|c| c.project != recent.project) else {
            continue;
        };
        if !pairs.insert((&recent.slug, &earlier.slug)) {
            continue;
        }
        if pairs.len() == 1 {
            out.push_str("\n## 不同项目里值得对照的经验\n\n");
        }
        out.push_str(&format!(
            "**[{topic}](../{})**\n\n",
            page_name("主题", &topic)
        ));
        for c in [earlier, recent] {
            out.push_str(&format!(
                "- {} · {}",
                c.project,
                c.evidence(1).trim_start_matches("- ")
            ));
        }
        out.push('\n');
        if pairs.len() >= 4 {
            break;
        }
    }
}

fn exploration(out: &mut String, cards: &[&Card]) {
    let sessions = cards
        .iter()
        .copied()
        .filter(|c| c.turns > 0)
        .collect::<Vec<_>>();
    if sessions.is_empty() {
        return;
    }
    let projects = groups(&sessions, |c| &c.project);
    out.push_str("\n## 对话中探索的方向\n\n按项目和月份归纳用户发言，主题来自抽样关键词。提问次数不能证明投入时长、意愿或成果。\n\n");
    let mut ranked = projects
        .iter()
        .map(|(name, group)| (name, group, group.iter().map(|c| c.turns).sum::<usize>()))
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| {
        b.1.len()
            .cmp(&a.1.len())
            .then(b.2.cmp(&a.2))
            .then(a.0.cmp(b.0))
    });
    for (name, group, count) in ranked.into_iter().take(12) {
        let mut topics = BTreeSet::new();
        for c in group {
            for t in &c.topics {
                if t != "待整理" {
                    topics.insert(t.as_str());
                }
            }
        }
        let themes = if topics.is_empty() {
            String::new()
        } else {
            format!(
                "，涉及{}",
                topics.into_iter().take(5).collect::<Vec<_>>().join("、")
            )
        };
        out.push_str(&format!(
            "- [{name}](../{}) · {} 个月，{count} 条用户发言{themes}（最近会话，{}）\n",
            page_name("项目", name),
            months(group),
            group[0].slug
        ));
    }
}

pub(super) fn annual(year: &str, cards: &[&Card]) -> String {
    let mut out =
        format!("# {year} 年度回顾\n\n[个人知识库](../README.md) · [个人档案](../个人档案.md)\n\n");
    if cards.is_empty() {
        out.push_str("这一年没有可用记录。\n");
        return out;
    }
    let monthly = groups(cards, |c| c.day.get(..7).unwrap_or(""));
    let personal = cards
        .iter()
        .copied()
        .filter(|c| c.personal())
        .collect::<Vec<_>>();
    let references = cards.iter().filter(|c| c.category == "reference").count();
    let turns = cards.iter().map(|c| c.turns).sum::<usize>();
    let hints = cards.iter().filter(|c| c.category == "history").count();
    out.push_str(&format!(
        "覆盖 {} 个月，有 {} 条个人记录、{references} 份资料",
        monthly.len(),
        personal.len()
    ));
    if turns > 0 {
        out.push_str(&format!("。从 {turns} 条用户发言中选出 {hints} 条会话线索"));
    }
    out.push_str(
        "。日期按事件或创建时间统计。成果来自记录中的陈述，计划、对话和参考资料均未计入成果。\n",
    );
    if !personal.is_empty() {
        let n = |cat: &str| personal.iter().filter(|c| c.category == cat).count();
        out.push_str(&format!(
            "\n本年记录了 {} 项决定、{} 项成果、{} 条经验和 {} 项计划。",
            n("decision"),
            n("outcome"),
            n("lesson"),
            n("plan")
        ));
        if let Some(c) = personal.iter().find(|c| c.category == "outcome") {
            out.push_str(&format!(
                "最近一次记录成果在 {}，见[{}](../../{}.md)。",
                c.day,
                c.title,
                super::source_name(&c.slug)
            ));
        }
        out.push('\n');
    }
    directions(&mut out, &personal);
    threads(&mut out, &personal);
    connections(&mut out, &personal);
    exploration(&mut out, cards);
    out.push_str("\n## 月度轨迹\n\n");
    for (m, items) in monthly {
        let notes = items.iter().filter(|c| c.personal()).count();
        let refs = items.iter().filter(|c| c.category == "reference").count();
        let turns = items.iter().map(|c| c.turns).sum::<usize>();
        let mut counts = Vec::new();
        if notes > 0 {
            counts.push(format!("{notes} 条记录"));
        }
        if refs > 0 {
            counts.push(format!("{refs} 份资料"));
        }
        if turns > 0 {
            counts.push(format!("{turns} 条发言"));
        }
        out.push_str(&format!("- [{m}](../月份/{m}.md) · {}", counts.join("、")));
        if let Some(c) = items
            .iter()
            .find(|c| matches!(c.category.as_str(), "outcome" | "decision"))
            .or_else(|| items.iter().find(|c| !c.history))
        {
            out.push_str(&format!(" · {} · {}", label(&c.category), c.title));
        }
        out.push('\n');
    }
    for kind in [
        "outcome",
        "decision",
        "lesson",
        "plan",
        "preference",
        "project",
        "fact",
        "reference",
        "history",
    ] {
        section(
            &mut out,
            label(kind),
            cards.iter().copied().filter(|c| c.category == kind),
            if kind == "history" { 8 } else { 12 },
            1,
        );
    }
    out.push_str("\n## 回顾时值得核实\n\n");
    if !personal.iter().any(|c| c.category == "outcome") {
        out.push_str("- 未找到已归类的个人成果。可补充交付物、验收或回款记录。\n");
    }
    if let Some(c) = personal.iter().find(|c| c.category == "plan") {
        out.push_str(&format!(
            "- “{}”后来是落实、调整还是放弃了？请用后续记录核实。\n",
            c.title
        ));
    }
    if let Some(c) = personal.iter().find(|c| c.category == "lesson") {
        out.push_str(&format!("- “{}”这条经验在哪个新项目里用过？\n", c.title));
    }
    if turns > 0 {
        out.push_str("- 会话摘录可能是转述或引用。请回看上下文，核实后再保存为个人记录。\n");
    }
    if months(cards) < 12 {
        out.push_str("- 空白月份表示缺少记录，不能据此判断那段时间的实际情况。\n");
    }
    out
}
