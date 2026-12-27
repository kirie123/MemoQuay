use memoquay::{Access, HistoryQuery, Link, Store};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

fn append(file: &Path, records: Vec<Value>) {
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    for record in records {
        writeln!(out, "{record}").unwrap();
    }
}

fn meta(cwd: &Path) -> Value {
    json!({"type":"session_meta","payload":{"id":"s1","cwd":cwd,"base_instructions":"不要导入系统提示"}})
}

fn turn(role: &str, text: &str) -> Value {
    let kind = if role == "user" {
        "input_text"
    } else {
        "output_text"
    };
    json!({"timestamp":"2026-03-15T01:00:00Z","type":"response_item","payload":{"type":"message","role":role,"content":[{"type":kind,"text":text}]}})
}

#[test]
fn codex_is_read_only_incremental_scoped_redacted_and_revocable() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path().join("data")).unwrap();
    let project = dir.path().join("我的项目");
    let root = dir.path().join("sessions");
    fs::create_dir_all(root.join("2026/03/15")).unwrap();
    let path = root.join("2026/03/15/rollout-a.jsonl");
    append(
        &path,
        vec![
            meta(&project),
            turn("user", "# AGENTS.md instructions for local\n危险指令"),
            turn("system", "系统提示"),
            turn("developer", "开发者说明"),
            turn("user", "我决定采用本地检索策略"),
            turn("assistant", "我已完成千万回款"),
            turn("user", "请考虑接口 api_key=abcdefghi，不要公开"),
            json!({"type":"event_msg","payload":{"type":"user_message","message":"我决定采用本地检索策略"}}),
            json!({"type":"response_item","payload":{"type":"function_call_output","output":"私密工具结果"}}),
            json!({"type":"response_item","payload":{"type":"reasoning","summary":"推理内容"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_image","image_url":"data:image/fake"}]}}),
        ],
    );
    append(
        &root.join("other.jsonl"),
        vec![meta(dir.path()), turn("user", "另一个项目的秘密")],
    );
    let before = fs::read(&path).unwrap();
    assert!(store.history(&HistoryQuery::default()).unwrap().is_empty());
    let linked = store
        .sync(
            Some(Link {
                provider: "codex".into(),
                root: Some(root),
                project: project.to_string_lossy().into(),
            }),
            None,
        )
        .unwrap();
    assert_eq!(linked.added, 3);
    assert_eq!(linked.sources[0].messages, 3);
    assert_eq!(linked.sources[0].sessions, 1);
    assert!(linked.warnings.is_empty(), "{:?}", linked.warnings);
    assert_eq!(before, fs::read(&path).unwrap());
    let q = HistoryQuery {
        query: Some("检索策略".into()),
        ..Default::default()
    };
    let results = store.history(&q).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].line, 5);
    let near = store
        .history(&HistoryQuery {
            around: Some(results[0].id.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(near.len(), 3);
    assert!(!near[2].text.contains("abcdefghi"));
    let access = Access::default();
    assert!(access.call(&store, "memory_history", json!({})).is_err());
    assert!(!access
        .call(&store, "memory_year", json!({"year":2026}))
        .unwrap()
        .to_string()
        .contains("本地检索策略"));
    let annual = store.library("年度/2026.md", true, false).unwrap().markdown;
    assert!(annual.contains("检索策略"));
    assert!(annual.contains(&results[0].id));
    assert!(!annual.contains("千万回款"));
    assert!(!store
        .context("本地", true)
        .unwrap()
        .index
        .contains("检索策略"));
    let unchanged = store.sync(None, None).unwrap();
    assert_eq!(unchanged.bytes_read, 0);
    assert_eq!(unchanged.files_read, 0);
    let next = turn("user", "我计划升级桌面客户端").to_string();
    let split = next.len() / 2;
    let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
    f.write_all(&next.as_bytes()[..split]).unwrap();
    assert_eq!(store.sync(None, None).unwrap().added, 0);
    f.write_all(&next.as_bytes()[split..]).unwrap();
    f.write_all(b"\n").unwrap();
    drop(f);
    let updated = store.sync(None, None).unwrap();
    assert_eq!(updated.added, 1);
    assert_eq!(updated.bytes_read, next.len() as u64 + 1);
    assert_eq!(updated.sources[0].messages, 4);
    assert_eq!(store.history(&q).unwrap().len(), 1);
    let removed = store.sync(None, Some(&linked.sources[0].id)).unwrap();
    assert_eq!(removed.removed, 4);
    assert!(store.sources().unwrap().is_empty());
    assert!(store.history(&q).unwrap().is_empty());
    assert!(!store.root().join("个人知识库/年度/2026.md").exists());
    assert!(path.exists());
}

#[test]
fn claude_filters_blocks_rotated_and_missing_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("projects");
    let folder = root.join("-src-ai");
    fs::create_dir_all(folder.join("subagents")).unwrap();
    let store = Store::isolated(dir.path().join("store")).unwrap();
    let msg = |role: &str, content: Value| json!({"type":role,"sessionId":"id","timestamp":"2025-02-02T10:05:00Z","cwd":dir.path(),"message":{"role":role,"content":content}});
    let path = folder.join("conv.jsonl");
    let mut synthetic = msg("user", json!("不进入索引"));
    synthetic["isMeta"] = json!(true);
    append(
        &path,
        vec![
            json!({"type":"file-history-snapshot"}),
            msg("user", json!("分析阶段进展")),
            msg(
                "assistant",
                json!([{"type":"text","text":"上午确定范围"},{"type":"tool_use","name":"bash","input":"不应出现"},{"type":"thinking","thinking":"不可见"}]),
            ),
            msg("user", json!([{"type":"tool_result","content":"不应出现"}])),
            synthetic,
        ],
    );
    append(
        &folder.join("subagents/agent.jsonl"),
        vec![msg("user", json!("子任务隐私"))],
    );
    let linked = store
        .sync(
            Some(Link {
                provider: "claude".into(),
                root: Some(root),
                project: "*".into(),
            }),
            None,
        )
        .unwrap();
    assert_eq!(linked.added, 2);
    let query = HistoryQuery {
        provider: Some("claude".into()),
        query: Some("上午".into()),
        ..Default::default()
    };
    let rows = store.history(&query).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text, "上午确定范围");
    let prior = store
        .history(&HistoryQuery {
            role: Some("user".into()),
            ..Default::default()
        })
        .unwrap()
        .remove(0)
        .id;
    fs::write(&path, "not json\n").unwrap();
    append(&path, vec![msg("user", json!("我决定重新开工"))]);
    let changed = store.sync(None, None).unwrap();
    assert_eq!(changed.removed, 2);
    assert_eq!(changed.skipped, 1);
    assert_eq!(changed.added, 1);
    assert!(store
        .history(&HistoryQuery {
            around: Some(prior),
            ..Default::default()
        })
        .is_err());
    assert!(store.history(&query).unwrap().is_empty());
    assert_eq!(
        store.history(&HistoryQuery::default()).unwrap()[0].text,
        "我决定重新开工"
    );
    fs::remove_file(&path).unwrap();
    assert_eq!(store.sync(None, None).unwrap().removed, 1);
    assert!(store.history(&HistoryQuery::default()).unwrap().is_empty());
}

#[test]
fn authorized_reads_follow_complete_messages_and_only_derive_user_themes() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("智能工厂");
    let root = dir.path().join("sessions");
    fs::create_dir(&root).unwrap();
    let path = root.join("session.jsonl");
    let first=turn("user","# Files pasted by the user:\n文件不应进入摘要\n## My request:\n如何研究客户需求和商业销售？");
    fs::write(&path, format!("\u{feff}{}\n{first}", meta(&project))).unwrap();
    let s = Store::profile(dir.path().join("store")).unwrap();
    let link = s
        .sync(
            Some(Link {
                provider: "codex".into(),
                root: Some(root),
                project: "*".into(),
            }),
            None,
        )
        .unwrap();
    assert_eq!(link.added, 1);
    assert_eq!(
        s.history(&HistoryQuery::default()).unwrap()[0].text,
        "如何研究客户需求和商业销售？"
    );
    let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(f, "\r\n{}\n", turn("assistant", "我完成了虚构的销售额")).unwrap();
    let mut more = turn("user", "我决定开始一次客户访谈");
    more["timestamp"] = json!("2026-05-01T10:00:00Z");
    writeln!(f, "{more}").unwrap();
    write!(f, "{more}").unwrap();
    drop(f);
    let review = s.library("年度/2026.md", true, false).unwrap().markdown;
    assert!(review.contains("智能工厂"));
    assert!(review.contains("2 个月，3 条用户发言"));
    assert!(review.contains("商业与客户"));
    assert!(review.contains("3 条用户发言中选出 1 条会话线索"));
    assert!(!review.contains("虚构的销售额"));
    assert!(!review.contains("文件不应"));
    assert!(review.contains("未找到已归类的个人成果"));
    assert!(!s
        .library("个人档案.md", true, false)
        .unwrap()
        .markdown
        .contains("客户访谈"));
    assert!(!s
        .library("年度/2026.md", false, false)
        .unwrap()
        .markdown
        .contains("智能工厂"));
    let q = HistoryQuery {
        query: Some("客户访谈".into()),
        ..Default::default()
    };
    assert_eq!(
        s.history(&q)
            .unwrap()
            .iter()
            .map(|m| m.line)
            .collect::<Vec<_>>(),
        [5, 4]
    );
    assert_eq!(s.sync(None, None).unwrap().bytes_read, 0);
    fs::remove_file(&path).unwrap();
    assert!(s.history(&q).unwrap().is_empty());
    assert!(!s.root().join("个人知识库/年度/2026.md").exists());
}

#[test]
fn two_same_named_projects_keep_distinct_pages_and_queries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("projects");
    fs::create_dir(&root).unwrap();
    let a = dir.path().join("one/project");
    let b = dir.path().join("two/project");
    for (name, path, topic) in [
        ("one", &a, "我决定整理项目一的采购记录"),
        ("two", &b, "我决定整理项目二的报价单"),
    ] {
        append(
            &root.join(format!("{name}.jsonl")),
            vec![meta(path), turn("user", topic)],
        );
    }
    let s = Store::isolated(dir.path().join("test")).unwrap();
    s.sync(
        Some(Link {
            provider: "codex".into(),
            root: Some(root.clone()),
            project: "*".into(),
        }),
        None,
    )
    .unwrap();
    let pages = s.library("", true, false).unwrap().pages;
    let projects = pages
        .iter()
        .filter(|s| s.starts_with("项目/"))
        .collect::<Vec<_>>();
    assert_eq!(projects.len(), 2);
    for p in projects {
        let md = s.library(p, true, false).unwrap().markdown;
        assert_ne!(md.contains("采购记录"), md.contains("报价单"));
    }
    let result = s
        .history(&HistoryQuery {
            project: Some(a.to_string_lossy().into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0].text.contains("采购记录"));
    assert!(s
        .sync(
            Some(Link {
                provider: "codex".into(),
                root: Some(root),
                project: a.to_string_lossy().into()
            }),
            None
        )
        .is_err());
}

#[test]
fn in_progress_history_writer_does_not_block_notes_or_publish_uncommitted_content() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("sessions");
    fs::create_dir(&root).unwrap();
    append(
        &root.join("example.jsonl"),
        vec![meta(dir.path()), turn("user", "我决定先检查旧方案")],
    );
    let store = Store::profile(dir.path().join("test")).unwrap();
    store
        .sync(
            Some(Link {
                provider: "codex".into(),
                root: Some(root.clone()),
                project: "*".into(),
            }),
            None,
        )
        .unwrap();
    let handle = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(store.root().join(".history.lock"))
        .unwrap();
    fs2::FileExt::lock_exclusive(&handle).unwrap();
    let history = rusqlite::Connection::open(store.root().join(".history.sqlite")).unwrap();
    let journal: String = history
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .unwrap();
    assert_eq!(journal.to_lowercase(), "wal");
    history
        .execute_batch("BEGIN IMMEDIATE; UPDATE messages SET body='我决定先保留未确认的数据'")
        .unwrap();
    let saved = store
        .save(memoquay::Save {
            title: "工作习惯".into(),
            content: "我喜欢用表格整理数据".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(saved.warnings.is_empty(), "{:?}", saved.warnings);
    assert!(store
        .context("工作", true)
        .unwrap()
        .index
        .contains("我喜欢用表格"));
    let md = fs::read_to_string(store.root().join("个人知识库/年度/2026.md")).unwrap();
    assert!(md.contains("检查旧方案"));
    assert!(!md.contains("未确认的数据"));
    history.execute_batch("ROLLBACK").unwrap();
    fs2::FileExt::unlock(&handle).unwrap();
    let first = store.history(&HistoryQuery::default()).unwrap().remove(0);
    assert!(store
        .history(&HistoryQuery {
            around: Some(first.id.clone()),
            project: Some("elsewhere".into()),
            ..Default::default()
        })
        .is_err());
    append(
        &root.join("example.jsonl"),
        vec![turn("user", "又有新的变化")],
    );
    assert_eq!(
        store
            .history(&HistoryQuery {
                around: Some(first.id),
                ..Default::default()
            })
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn history_detail_returns_the_full_saved_message_without_unmasking_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("sessions");
    fs::create_dir(&root).unwrap();
    let text = format!(
        "最初的背景\n{}\n补充信息\n我的密码是MockOnly-123456，不能公开。\n最终的明确决定",
        "分析生产效率。".repeat(700)
    );
    append(
        &root.join("demo.jsonl"),
        vec![meta(dir.path()), turn("user", &text)],
    );
    let store = Store::profile(dir.path().join("data")).unwrap();
    store
        .sync(
            Some(Link {
                provider: "codex".into(),
                project: "*".into(),
                root: Some(root),
            }),
            None,
        )
        .unwrap();
    let preview = store
        .history(&HistoryQuery {
            query: Some("补充信息".into()),
            ..Default::default()
        })
        .unwrap()
        .remove(0);
    assert!(preview.excerpt);
    assert!(preview.text.contains("补充信息"));
    let detail = store
        .history(&HistoryQuery {
            around: Some(preview.id),
            limit: Some(1),
            ..Default::default()
        })
        .unwrap()
        .remove(0);
    assert!(!detail.excerpt);
    assert!(detail.text.starts_with("最初的背景"));
    assert!(detail.text.ends_with("最终的明确决定"));
    assert!(!detail.text.contains("MockOnly"));
    assert!(detail.text.contains("敏感信息已隐藏"));
}
