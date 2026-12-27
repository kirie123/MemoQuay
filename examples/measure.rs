use memoquay::{HistoryQuery, Link, Query, Save, Store};
use serde_json::json;
use std::{
    fs,
    io::{BufWriter, Write},
    time::Instant,
};

fn sample(label: &str, n: usize, mut run: impl FnMut()) {
    let mut ms = Vec::new();
    for _ in 0..n {
        let started = Instant::now();
        run();
        ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    ms.sort_by(f64::total_cmp);
    println!(
        "{label:24} n={n:2} median={:.1}ms max={:.1}ms",
        ms[n / 2],
        ms[n - 1]
    );
}

fn main() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path().join("profile")).unwrap();
    let sessions = dir.path().join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    fs::create_dir_all(store.root()).unwrap();
    for i in 0..2000 {
        let text=format!("---\ntitle: 工程进展 {i}\nproject: 测试项目{}\ncreated: 2026-{:02}-01T04:05:06Z\n---\n本地检索需要保留客户记录和技术评审。{}\n{}",i%15,i%12+1,"后续讨论产品、市场和团队协作，设计具体交付步骤。".repeat(12),if i==42 {"深海勘测"}else{""});
        fs::write(store.root().join(format!("test-{i}.md")), text).unwrap();
    }
    for i in 0..100 {
        let mut f = BufWriter::new(fs::File::create(sessions.join(format!("{i}.jsonl"))).unwrap());
        writeln!(f,"{}",json!({"type":"session_meta","payload":{"cwd":dir.path().join(format!("项目{}",i%4)),"id":format!("demo-{i}")}})).unwrap();
        for j in 0..100 {
            let text = if j == 0 {
                format!("我决定研究数据检索方法，第{i}组")
            } else if j == 55 && i == 30 {
                String::from("双语航海日志")
            } else {
                format!("第{i}组第{j}次，介绍开放的企业数据管理思路和接入已有业务流程的实践经验。")
            };
            writeln!(f,"{}",json!({"timestamp":"2026-05-02T08:00:00Z","type":"response_item","payload":{"type":"message","role":if j%2==0 {"user"}else{"assistant"},"content":[{"type":"text","text":text}]}})).unwrap();
        }
    }
    sample("cold index 2000 notes", 1, || {
        let r = store.inspect(false).unwrap();
        assert_eq!(r.memories, 2000);
    });
    for q in ["", "深海勘测", "客户", "客"] {
        sample(&format!("query '{q}'"), 9, || {
            let r = store
                .query(&Query {
                    query: q.into(),
                    ..Default::default()
                })
                .unwrap();
            assert!(!r.items.is_empty());
            if q == "深海勘测" {
                assert_eq!(r.items[0].slug, "test-42");
            }
        });
    }
    sample("context", 9, || {
        assert!(!store
            .context("帮我找到相关客户的资料，看看具体的产品交付步骤", false)
            .unwrap()
            .index
            .is_empty())
    });
    sample("publish", 1, || {
        assert!(store.library("", true, true).unwrap().warnings.is_empty());
    });
    sample("link 10000 messages", 1, || {
        let r = store
            .sync(
                Some(Link {
                    provider: "codex".into(),
                    root: Some(sessions.clone()),
                    project: "*".into(),
                }),
                None,
            )
            .unwrap();
        assert_eq!(r.added, 10000);
    });
    sample("repeat sync", 5, || {
        let r = store.sync(None, None).unwrap();
        assert_eq!(r.bytes_read, 0);
    });
    sample("history query", 9, || {
        let r = store
            .history(&HistoryQuery {
                query: Some("航海日志".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(r.len(), 1);
    });
    sample("year", 5, || {
        assert!(store
            .library("年度/2026.md", true, false)
            .unwrap()
            .markdown
            .contains("2026"));
    });
    sample("save and publish", 5, || {
        assert!(store
            .save(Save {
                title: "评审结论".into(),
                content: "我决定继续评估实际效益".into(),
                ..Default::default()
            })
            .unwrap()
            .warnings
            .is_empty());
    });
    for file in [".catalog.sqlite", ".history.sqlite"] {
        println!(
            "{file} {} bytes",
            fs::metadata(store.root().join(file)).unwrap().len()
        );
    }
}
