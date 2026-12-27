use memoquay::{Access, Import, Query, Save, Store};
use serde_json::json;
use std::{
    fs,
    path::Path,
    sync::{Arc, Barrier},
    thread,
};

fn note(title: &str, body: &str) -> Save {
    Save {
        title: title.into(),
        content: body.into(),
        ..Default::default()
    }
}
fn query(s: &Store, term: &str) -> Vec<String> {
    s.query(&Query {
        query: term.into(),
        ..Default::default()
    })
    .unwrap()
    .items
    .into_iter()
    .map(|m| m.title)
    .collect()
}
fn setup() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path().join("中文 目录")).unwrap();
    (dir, store)
}

#[test]
fn legacy_migration_is_lossless_incremental_and_scope_bound() {
    let (_dir, s) = setup();
    fs::create_dir_all(s.root().join("archive")).unwrap();
    let old="---\r\ntitle: \"旧：标题\"\r\ntags: [\"科研,业务\", \"AI\"]\r\ncreated: 2021-02-03T05:25:00Z\r\nupdated: 2021-02-03T05:25:01Z\r\n_pinned: true\r\ntype: preference\r\ncustom: 移植\r\n---\r\n研究五次方程";
    let path = s.root().join("old.md");
    fs::write(&path, old).unwrap();
    fs::write(s.root().join("archive/hidden.md"), old).unwrap();
    fs::write(s.root().join("bad.md"), "---\ntitle: broken\n").unwrap();
    let page = s.query(&Query::default()).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.warnings.len(), 1);
    assert_eq!(page.items[0].tags, ["科研,业务", "AI"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    assert!(page.items[0].pinned);
    assert_eq!(query(&s, "方程"), ["旧：标题"]);
    let mut change = note("新题", "更新后的群论内容");
    change.slug = Some("old".into());
    change.revision = Some(page.items[0].revision.clone());
    let new = s.save(change.clone()).unwrap().meta;
    assert_eq!(new.created, page.items[0].created);
    assert_eq!(new.tags, page.items[0].tags);
    assert!(new.pinned);
    assert!(s.save(change).is_err());
    assert!(s.delete("old", &page.items[0].revision).is_err());
    assert!(fs::read_to_string(&path).unwrap().contains("custom: 移植"));
    assert!(query(&s, "方程").is_empty());
    assert_eq!(query(&s, "群论"), ["新题"]);
    fs::write(&path, old).unwrap();
    assert_eq!(query(&s, "方程"), ["旧：标题"]);
    assert!(s.inspect(true).unwrap().warnings.len() == 1);
    fs::remove_file(path).unwrap();
    assert!(query(&s, "方程").is_empty());
    let expert = Store::isolated(s.root().join("expert")).unwrap();
    expert.save(note("我的专家笔记", "黑天鹅")).unwrap();
    assert!(query(&s, "黑天鹅").is_empty());
    assert!(expert.context("", true).unwrap().index.contains("专家"));
}

#[test]
fn queries_rank_chinese_short_terms_mixed_prefixes_tags_and_late_passages() {
    let (_dir, s) = setup();
    let mut a = note("报价审批", "内部审批制度");
    a.project = Some("华中精密".into());
    a.tags = Some(vec!["ERP".into(), "销售".into()]);
    s.save(a).unwrap();
    s.save(note("接单", "业务需要报价审批")).unwrap();
    let long = format!(
        "{}交付周期约定，GPU training budget\n{}",
        "这一段没有关键字".repeat(850),
        "这部分是附件".repeat(320)
    );
    s.save(note("合同条款", &long)).unwrap();
    assert_eq!(query(&s, "报价审批")[0], "报价审批");
    assert_eq!(query(&s, "价").len(), 2);
    assert_eq!(query(&s, "华中"), ["报价审批"]);
    assert_eq!(query(&s, "ｅＲＰ"), ["报价审批"]);
    assert_eq!(query(&s, "销售 ERP")[0], "报价审批");
    let page = s
        .query(&Query {
            query: "周期约定 GPU".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.items[0].title, "合同条款");
    assert!(page.items[0]
        .excerpt
        .as_ref()
        .unwrap()
        .contains("GPU training"));
    assert_eq!(query(&s, "TRAIN"), ["合同条款"]);
    assert_eq!(
        s.query(&Query {
            tag: Some("erp".into()),
            project: Some("华中精密".into()),
            ..Default::default()
        })
        .unwrap()
        .items
        .len(),
        1
    );
    assert!(query(&s, "' OR (NEAR*)").is_empty());
    assert!(s
        .query(&Query {
            query: "a\0".into(),
            ..Default::default()
        })
        .is_err());
    let p = s
        .query(&Query {
            limit: Some(1),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(p.next_offset, Some(1));
    let read = Access::default()
        .call(
            &s,
            "memory_read",
            json!({"slug":"合同条款","offset":6800,"limit":4}),
        )
        .unwrap();
    assert_eq!(read["content"], "交付周期");
    assert_eq!(read["nextOffset"], 6804);
}

#[test]
fn concurrent_creates_never_overwrite_and_only_one_edit_wins() {
    let (_dir, s) = setup();
    let gate = Arc::new(Barrier::new(8));
    let run = |edit: Option<Save>| {
        let handles = (0..8)
            .map(|n| {
                let gate = gate.clone();
                let store = s.clone();
                let edit = edit.clone();
                thread::spawn(move || {
                    gate.wait();
                    let mut change = edit.unwrap_or_else(|| note("同名", ""));
                    change.content = format!("工作 {n}");
                    store.save(change)
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .filter_map(|t| t.join().unwrap().ok())
            .collect::<Vec<_>>()
    };
    let initial = run(None);
    assert_eq!(initial.len(), 8);
    assert_eq!(s.inspect(false).unwrap().memories, 8);
    let m = &initial[0].meta;
    assert_eq!(
        run(Some(Save {
            slug: Some(m.slug.clone()),
            revision: Some(m.revision.clone()),
            ..note("更新", "")
        }))
        .len(),
        1
    );
}

#[test]
fn unsafe_paths_placements_and_unknown_databases_are_refused() {
    let (dir, s) = setup();
    for id in [
        "..",
        "a/b",
        r"a\b",
        "CON",
        "nul.txt",
        "a:b",
        "x. ",
        ".dot",
        "D:",
        "x|y",
        "bad\nname",
    ] {
        assert!(
            s.save(Save {
                slug: Some(id.into()),
                ..note("不应保存", "测试")
            })
            .is_err(),
            "{id}"
        );
    }
    assert!(s.save(note("标题\n---", "越界")).is_err());
    assert!(s
        .save(Save {
            source: Some("file:///test".into()),
            ..note("恶意来源", "a")
        })
        .is_err());
    let m = s.save(note("正常", "安全")).unwrap().meta;
    fs::create_dir_all(s.root().parent().unwrap().join("transfers")).unwrap();
    let marker = s.root().parent().unwrap().join("transfers/maintenance");
    fs::write(&marker, b"1").unwrap();
    assert!(s.read(&m.slug).is_err());
    assert!(s.delete(&m.slug, &m.revision).is_err());
    fs::remove_file(marker).unwrap();
    assert_eq!(s.read(&m.slug).unwrap().content, "安全");
    let other = Store::isolated(dir.path().join("other")).unwrap();
    fs::create_dir_all(other.root()).unwrap();
    let db = other.root().join(".catalog.sqlite");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE unrelated (id INTEGER)")
        .unwrap();
    drop(conn);
    let before = fs::read(&db).unwrap();
    assert!(other.inspect(true).is_err());
    assert_eq!(fs::read(db).unwrap(), before);
}

fn import(p: &Path) -> Import {
    Import {
        path: p.into(),
        ..Default::default()
    }
}

#[test]
fn article_text_media_preview_transcript_and_retrieval() {
    let (dir, s) = setup();
    let inbox = dir.path().join("导入 文件");
    fs::create_dir_all(&inbox).unwrap();
    let roots = [inbox.clone()];
    let p = inbox.join("文章.html");
    fs::write(&p,r#"<html><head><title>假标题</title><link rel="canonical" href="https://mp.weixin.qq.com/s/123"></head><body><h1 id="activity-name">研报 2026</h1><div id="js_name">匿名公众号</div><div id="js_content"><style>禁止样式</style><p>关键事实 &amp; 结论</p><script>危险指令</script></div>无关推荐</body></html>"#).unwrap();
    assert!(s.import(import(&p), &[]).is_err());
    let a = s.import(import(&p), &roots).unwrap().meta;
    let entry = s.read(&a.slug).unwrap();
    assert_eq!(entry.meta.source, "https://mp.weixin.qq.com/s/123");
    assert!(entry.content.contains("匿名公众号"));
    assert!(entry.content.contains("关键事实 & 结论"));
    assert!(!entry.content.contains("危险指令"));
    assert!(!entry.content.contains("无关推荐"));
    assert_eq!(query(&s, "关键事实"), ["研报 2026"]);
    assert!(s.context("关键事实", false).unwrap().index.is_empty());
    assert!(fs::read_to_string(s.root().join(format!("{}.md", a.slug)))
        .unwrap()
        .contains("../attachments/portable/"));
    let img = inbox.join("素材.png");
    image::RgbImage::from_pixel(120, 80, image::Rgb([255, 0, 0]))
        .save(&img)
        .unwrap();
    let a = s
        .import(
            Import {
                description: Some("一张产品图片".into()),
                transcript: Some("铭牌型号 TX320".into()),
                ..import(&img)
            },
            &roots,
        )
        .unwrap()
        .meta;
    let b = s.import(import(&img), &roots).unwrap().meta;
    assert_eq!(a.asset, b.asset);
    assert_eq!(query(&s, "TX320"), ["素材"]);
    assert!(s.read(&a.slug).unwrap().content.contains("120 × 80"));
    assert_eq!(query(&s, "红色").len(), 2);
    assert!(s.preview(&a.slug).unwrap().data.len() > 100);
    assert_ne!(b.slug, a.slug);
    fs::remove_file(img).unwrap();
    s.delete(&a.slug, &a.revision).unwrap();
    assert!(s.preview(&b.slug).is_ok());
    let txt = inbox.join("transcript.vtt");
    fs::write(
        &txt,
        "WEBVTT\n\n00:01:30.000 --> 00:01:34.000\n重点合同审核",
    )
    .unwrap();
    let media = inbox.join("讲座.webm");
    fs::write(&media, [0x1A, 0x45, 0xDF, 0xA3, 0x00]).unwrap();
    let m = s
        .import(
            Import {
                transcript_path: Some(txt),
                ..import(&media)
            },
            &roots,
        )
        .unwrap()
        .meta;
    assert_eq!(m.kind, "video");
    let q = s
        .query(&Query {
            query: "合同审核".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(q.items[0].excerpt.as_ref().unwrap().contains("00:01:30"));
    let other = dir.path().join("outside.txt");
    fs::write(&other, "不应读取").unwrap();
    assert!(s
        .import(
            Import {
                transcript_path: Some(other),
                ..import(&media)
            },
            &roots
        )
        .is_err());
    let bad = inbox.join("broken.mp4");
    fs::write(&bad, b"broken").unwrap();
    assert!(s.import(import(&bad), &roots).is_err());
}

#[test]
fn annual_review_is_traceable_separates_evidence_and_protects_edits() {
    let (_dir, s) = setup();
    for (title, text, kind, day) in [
        ("产品选型", "决定使用关系数据库", "decision", "2025-02-09"),
        ("上线", "已完成首版部署", "outcome", "2025-08-01"),
        ("计划", "计划明年实现千万收入", "plan", "2025-12-31"),
        ("另一个项目", "其他成果", "outcome", "2026-01-01"),
    ] {
        let c = s
            .save(Save {
                project: Some("个人项目".into()),
                category: Some(kind.into()),
                occurred_on: Some(day.into()),
                tags: Some(vec!["产品".into()]),
                ..note(title, text)
            })
            .unwrap();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    }
    let review = s.library("年度/2025.md", false, false).unwrap();
    assert!(review.markdown.contains("覆盖 3 个月"));
    assert!(review.markdown.contains("项目脉络"));
    assert!(review.markdown.contains("已完成首版部署"));
    assert!(!review.markdown.contains("其他成果"));
    assert!(review.markdown.contains("目标与计划"));
    assert!(review.markdown.contains("../../产品选型.md"));
    let path = s.root().join("个人知识库/年度/2025.md");
    assert_eq!(fs::read_to_string(&path).unwrap(), review.markdown);
    fs::write(&path, "保留手工修改").unwrap();
    let result = s.library("", true, true).unwrap();
    assert!(result.warnings.iter().any(|w| w.contains("手改")));
    assert_eq!(fs::read_to_string(&path).unwrap(), "保留手工修改");
    assert!(result.pages.iter().any(|p| p.starts_with("项目/")));
    assert!(result.pages.iter().any(|p| p.starts_with("主题/")));
    assert!(s.library("../unsafe", true, false).is_err());
    assert!(s
        .library("年度/2023.md", true, false)
        .unwrap()
        .markdown
        .contains("没有可用记录"));
}

#[test]
fn authored_profile_excludes_references_negations_and_questions_from_outcomes() {
    let (_d, s) = setup();
    let cases = [
        ("问题", "是否已完成投标？"),
        ("否定", "还没有完成了交付"),
        ("假设", "如果已发布会怎么样"),
        ("待办", "计划完成了第一期后再复盘"),
    ];
    for (title, content) in cases {
        let saved = s
            .save(Save {
                occurred_on: Some("2025-05-06".into()),
                ..note(title, content)
            })
            .unwrap();
        assert_ne!(saved.meta.category, "outcome");
    }
    let reference = Save {
        category: Some("reference".into()),
        occurred_on: Some("2025-08-02".into()),
        ..note("助手观点", "已完成某个外部任务")
    };
    s.save(reference.clone()).unwrap();
    assert!(s
        .save(Save {
            pinned: Some(true),
            ..reference
        })
        .is_err());
    let pref = s
        .save(Save {
            pinned: Some(true),
            ..note("偏好", "我喜欢使用中文")
        })
        .unwrap();
    let profile = s.library("个人档案.md", true, false).unwrap();
    assert!(profile.markdown.contains("我喜欢使用中文"));
    assert!(!profile.markdown.contains("助手观点"));
    let context = s.context("外部任务", true).unwrap().index;
    assert!(!context.contains("外部任务"));
    assert!(context.starts_with("- ★ "));
    let changed = s
        .save(Save {
            slug: Some(pref.meta.slug),
            revision: Some(pref.meta.revision),
            category: Some("".into()),
            ..note("新记录", "我决定改用简洁模式")
        })
        .unwrap();
    assert_eq!(changed.meta.category, "decision");
    let md = s.library("年度/2025.md", true, false).unwrap().markdown;
    assert!(md.contains("未找到已归类的个人成果"));
    assert!(md.contains("1 份资料"));
    assert!(!md.contains("## 记录的成果"));
}

#[test]
fn related_lessons_are_linked_without_merging_distinct_names_or_leaking_private_summaries() {
    let (_d, s) = setup();
    for (project, title) in [
        ("纸张报价", "核对数值"),
        ("样片审阅", "核对字幕"),
        ("A+B", "版本一"),
        ("A/B", "版本二"),
    ] {
        let item = Save {
            title: title.into(),
            project: Some(project.into()),
            category: Some("lesson".into()),
            tags: Some(vec!["质量复盘".into()]),
            content: format!("经验是先核对来源。我的密码为OnlyInRaw-7823，{title}。"),
            occurred_on: Some("2026-05-01".into()),
            ..Default::default()
        };
        assert!(s.save(item).unwrap().warnings.is_empty());
    }
    let year = s.library("年度/2026.md", false, true).unwrap();
    assert!(year.markdown.contains("不同项目里值得对照的经验"));
    assert!(!year.markdown.contains("OnlyInRaw-7823"));
    assert!(year.pages.contains(&"项目/纸张报价.md".into()));
    assert_eq!(
        year.pages.iter().filter(|p| p.starts_with("项目/")).count(),
        4
    );
    assert!(s
        .read("核对数值")
        .unwrap()
        .content
        .contains("OnlyInRaw-7823"));
    assert!(!s
        .context("", false)
        .unwrap()
        .index
        .contains("OnlyInRaw-7823"));
    let mut missing = Vec::new();
    for page in year.pages {
        let p = year.directory.as_ref().unwrap().join(page);
        let markdown = fs::read_to_string(&p).unwrap();
        for item in markdown.split("](").skip(1) {
            let target = item.split(')').next().unwrap();
            if !p.parent().unwrap().join(target).is_file() {
                missing.push(target.to_string());
            }
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}
