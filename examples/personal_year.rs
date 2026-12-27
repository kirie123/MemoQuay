use memoquay::{Link, Save, Store};
use serde_json::json;
use std::{env, fs, io::Write, path::PathBuf};

fn main() -> Result<(), String> {
    let path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("请提供一个尚不存在的绝对目录")?;
    let store = Store::profile(&path)?;
    fs::create_dir(&path).map_err(|e| format!("只在全新目录创建演示资料：{e}"))?;
    let examples = [
        (
            "2025-12-20",
            "",
            "preference",
            "我的协作方式",
            "我偏好先看原始数据和可运行的样例，再决定是否继续投入。",
            "协作方法",
        ),
        (
            "2026-01-08",
            "工厂报价助手",
            "plan",
            "从报价慢的问题开始",
            "计划跟一线销售核对每个步骤，不预设需要开发哪些功能。",
            "客户访谈",
        ),
        (
            "2026-02-12",
            "工厂报价助手",
            "decision",
            "第一版只做遗漏检查",
            "折扣需要审批。我决定只标出报价单缺失的字段，最终报价由销售负责人确认。",
            "人机协作",
        ),
        (
            "2026-03-06",
            "工厂报价助手",
            "outcome",
            "完成第一轮试用",
            "同事用 20 份匿名样单做了复核，查出 4 份缺少交期。样例没有真实订单或回款。",
            "客户访谈",
        ),
        (
            "2026-04-18",
            "工厂报价助手",
            "lesson",
            "观察客户怎么改表",
            "只统计处理速度会漏掉返工成本。下次保留修改前后两份报价单。",
            "交付复盘",
        ),
        (
            "2026-05-13",
            "工厂报价助手",
            "plan",
            "补充第二轮验证",
            "计划复核提示是否减少返工，并向客户确认愿意付费的环节。",
            "客户访谈",
        ),
        (
            "2026-06-11",
            "工厂报价助手",
            "reference",
            "一篇关于销售自动化的文章",
            "作者认为自动报价可以减少沟通成本。这个判断还需要验证。",
            "阅读",
        ),
        (
            "2026-07-09",
            "工艺短片",
            "decision",
            "从真实问题选题",
            "每条视频只讲一个销售现场碰到的问题，先用匿名案例试讲。",
            "客户访谈",
        ),
        (
            "2026-08-21",
            "工艺短片",
            "outcome",
            "交付两条讲解样片",
            "制作了交期和材料规格两条演示样片，交由同事逐条核对字幕。",
            "人机协作",
        ),
        (
            "2026-09-09",
            "工艺短片",
            "lesson",
            "找到修改成本最高的一步",
            "复盘发现，录完视频再核对术语会导致返工，先确认术语表更方便。",
            "交付复盘",
        ),
        (
            "2026-10-22",
            "工艺短片",
            "plan",
            "测试样片是否有用",
            "打算记录客户看完后仍会追问的问题，决定下一批选题。",
            "客户访谈",
        ),
        (
            "2026-12-02",
            "",
            "preference",
            "记录证据",
            "我喜欢在项目复盘里把计划、试验、实际成交分开写。",
            "协作方法",
        ),
    ];
    for (day, project, category, title, body, tag) in examples {
        let saved = store.save(Save {
            title: title.into(),
            content: format!("{body}\n\n演示用虚构记录，不代表真实个人经历。"),
            occurred_on: Some(day.into()),
            project: Some(project.into()),
            category: Some(category.into()),
            kind: Some(
                if category == "reference" {
                    "article"
                } else {
                    "note"
                }
                .into(),
            ),
            tags: Some(vec![tag.into()]),
            pinned: Some(category == "preference"),
            ..Default::default()
        })?;
        if !saved.warnings.is_empty() {
            return Err(saved.warnings.join("；"));
        }
    }
    for (provider, project, date, messages) in [
        (
            "codex",
            "工厂报价助手",
            "2026-01-08",
            [
                "怎样访谈销售同事，确认哪些地方最容易漏填？",
                "我决定先验证交期遗漏的情况。",
            ],
        ),
        (
            "claude",
            "工艺短片",
            "2026-10-24",
            [
                "如何把报价中的常见问题做成讲解视频？",
                "我计划将字幕和术语表放在同一目录。",
            ],
        ),
    ] {
        let root = path.join(provider);
        fs::create_dir(&root).map_err(|e| e.to_string())?;
        let mut lines = fs::File::create(root.join("example.jsonl")).map_err(|e| e.to_string())?;
        let cwd = path.join(project);
        if provider == "codex" {
            writeln!(
                lines,
                "{}",
                json!({"type":"session_meta","payload":{"cwd":cwd,"id":"demo"}})
            )
            .map_err(|e| e.to_string())?;
        }
        for (i, txt) in messages.iter().enumerate() {
            let t = format!("{date}T08:0{i}:00Z");
            let row = if provider == "codex" {
                json!({"timestamp":t,"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":txt}]}})
            } else {
                json!({"timestamp":t,"type":"user","message":{"role":"user","content":txt},"sessionId":"demo","cwd":cwd})
            };
            writeln!(lines, "{row}").map_err(|e| e.to_string())?;
        }
        drop(lines);
        let report = store.sync(
            Some(Link {
                provider: provider.into(),
                root: Some(root),
                project: cwd.to_string_lossy().into_owned(),
            }),
            None,
        )?;
        if report.added != 2 || !report.warnings.is_empty() {
            return Err(format!("{report:?}"));
        }
    }
    let report = store.library("年度/2026.md", true, true)?;
    println!("仅含虚构示例，生成 {} 页", report.pages.len());
    println!(
        "{}",
        report.directory.unwrap().join("年度/2026.md").display()
    );
    Ok(())
}
