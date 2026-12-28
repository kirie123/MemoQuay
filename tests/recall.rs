use memoquay::{Access, Mcp, McpOptions, Query, Store};
use serde_json::{json, Value};
use std::collections::HashSet;

struct Client {
    _temp: tempfile::TempDir,
    store: Store,
    mcp: Mcp,
}

impl Client {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::profile(temp.path()).unwrap();
        let mut mcp = Mcp::new(McpOptions {
            compact: true,
            allow_save: true,
        });
        let access = Access::default();
        let init=mcp.respond(&store,&access,json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
        let guidance = init["result"]["instructions"].as_str().unwrap();
        let preview: String = guidance.chars().take(240).collect();
        for signal in ["memory_save", "memory_list", "brief=true", "memory_search"] {
            assert!(preview.contains(signal));
        }
        assert!(guidance.chars().count() <= 512);
        mcp.respond(
            &store,
            &access,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        );
        Self {
            _temp: temp,
            store,
            mcp,
        }
    }
    fn invoke(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let resp=self.mcp.respond(&self.store,&Access::default(),json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap();
        assert!(resp.get("error").is_none(), "{resp}");
        let body = resp["result"]["content"][0]["text"].as_str().unwrap();
        if resp["result"]["isError"] == true {
            return Err(body.into());
        }
        Ok(serde_json::from_str(body).unwrap())
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.invoke(name, args).unwrap()
    }
    fn search(&mut self, q: &str) -> Value {
        self.call("memory_search", json!({"query":q}))
    }
    fn note(&mut self, title: &str, content: &str) {
        self.call("memory_save", json!({"title":title,"content":content}));
    }
}

#[test]
fn distinct_terms_beat_repeated_metadata_and_keep_separate_passages_navigable() {
    let mut c = Client::new();
    for i in 0..5 {
        c.call(
            "memory_save",
            json!({"title":format!("发布通知{i}"),"content":"发布 发布 发布","tags":["发布"]}),
        );
    }
    let content = format!(
        "海风观测资料。{}夜航记录。{}复核。",
        "间隔🌿\n".repeat(710),
        "补充🌱".repeat(1170)
    );
    c.note("航线对照", &content);
    c.note("另一条", "夜航计划拟于本季发布。");
    let q = "海风 夜航 发布";
    let first = c.search(q);
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_eq!(first["nextOffset"], 2);
    assert_eq!(first["coverage"]["termCount"], 3);
    assert_eq!(first["coverage"]["bestInOneNote"], 2);
    assert!(first["coverage"]["hint"].is_string());
    let best = &first["items"][0];
    assert_eq!(best["slug"], "航线对照");
    assert_eq!(best["matchedTerms"], json!(["海风", "夜航"]));
    let other = &best["otherPassages"][0];
    let main_page = c.call(
        "memory_read",
        json!({"slug":best["slug"],"offset":best.get("readOffset").cloned().unwrap_or(json!(0))}),
    );
    let extra = c.call(
        "memory_read",
        json!({"slug":best["slug"],"offset":other["readOffset"],"revision":main_page["revision"]}),
    );
    let witness = other["matchedTerms"][0].as_str().unwrap();
    assert!(extra["content"].as_str().unwrap().contains(witness));
    assert!(!main_page["content"].as_str().unwrap().contains(witness));
    let full = c
        .store
        .query(&Query {
            query: q.into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(full.items.len(), 7);
    assert_eq!(full.items[0].slug, "航线对照");
    let mut slugs = Vec::new();
    loop {
        let hit = c.call(
            "memory_search",
            json!({"query":q,"limit":1,"offset":slugs.len()}),
        );
        slugs.push(hit["items"][0]["slug"].as_str().unwrap().to_owned());
        if hit["nextOffset"].is_null() {
            break;
        }
        assert_eq!(hit["nextOffset"], slugs.len());
        assert!(slugs.len() < 8);
    }
    assert_eq!(
        slugs,
        full.items.into_iter().map(|m| m.slug).collect::<Vec<_>>()
    );
}

#[test]
fn fragmented_evidence_is_diverse_deduplicated_and_project_scoped() {
    let mut c = Client::new();
    for i in 0..7 {
        c.call(
            "memory_save",
            json!({"title":format!("archive{i}"),"content":"ARCHIVE","project":"北馆"}),
        );
    }
    c.call(
        "memory_save",
        json!({"title":"展期","content":"下月闭馆。","project":"北馆"}),
    );
    c.call(
        "memory_save",
        json!({"title":"外部记录","content":"Archive 闭馆 复核","project":"南馆"}),
    );
    let query = "ＡＲＣＨＩＶＥ archive 闭馆 复核";
    let page = c.call(
        "memory_search",
        json!({"query":query,"project":"北馆","limit":2}),
    );
    assert_eq!(page["coverage"]["termCount"], 3);
    assert_eq!(page["coverage"]["bestInOneNote"], 1);
    assert_eq!(page["coverage"]["missingTerms"], json!(["复核"]));
    assert_eq!(page["items"][1]["slug"], "展期");
    assert_eq!(page["nextOffset"], 2);
    let mut all = HashSet::new();
    loop {
        let next = c.call(
            "memory_search",
            json!({"query":query,"project":"北馆","limit":3,"offset":all.len()}),
        );
        for m in next["items"].as_array().unwrap() {
            assert_eq!(m["project"], "北馆");
            assert!(all.insert(m["slug"].as_str().unwrap().to_owned()));
        }
        if next["nextOffset"].is_null() {
            break;
        }
        assert_eq!(next["nextOffset"], all.len());
    }
    assert_eq!(all.len(), 8);
    let unfiltered = c.search(query);
    assert_eq!(unfiltered["coverage"]["bestInOneNote"], 3);
    assert!(unfiltered["coverage"].get("hint").is_none());
    assert_eq!(unfiltered["items"][0]["slug"], "外部记录");
    assert_eq!(unfiltered["nextOffset"], 1);
    let empty = c.search("潮汐 海岛");
    assert_eq!(empty["coverage"]["bestInOneNote"], 0);
    assert_eq!(empty["items"], json!([]));
    let one = c.search("闭馆");
    assert!(one.get("coverage").is_none());
    assert!(one["items"][0].get("matchedTerms").is_none());
}

#[test]
fn empty_index_is_distinct_from_a_miss_or_an_indexing_error() {
    let mut c = Client::new();
    let page = c.search("报警 展示");
    assert_eq!(page["emptyIndex"], true);
    assert!(page["hint"].is_string() && page["coverage"].get("hint").is_none());
    assert_eq!(c.call("memory_list", json!({}))["emptyIndex"], true);
    for filter in [
        json!({"project":"a","brief":true}),
        json!({"category":"plan"}),
        json!({"offset":1}),
    ] {
        assert!(c.call("memory_list", filter).get("emptyIndex").is_none());
    }
    let invalid = c.store.root().join("invalid.md");
    std::fs::write(&invalid, [0xff, 0xfe]).unwrap();
    let issue = c.search("报警");
    assert!(issue["warningCount"].as_u64().unwrap() > 0 && issue.get("emptyIndex").is_none());
    std::fs::remove_file(invalid).unwrap();
    c.note("样单", "待人工复核");
    let miss = c.search("报警 展示");
    assert!(miss["items"].as_array().unwrap().is_empty());
    assert!(miss.get("emptyIndex").is_none());
    assert!(miss["coverage"]["hint"].is_string());
}

#[test]
fn coverage_labels_do_not_echo_secrets_or_oversized_terms() {
    let mut c = Client::new();
    c.note("雨季", "本月统计。");
    let protected = c.search("雨季 password=sampleprivate");
    assert_eq!(protected["coverage"]["termCount"], 2);
    assert!(!protected.to_string().contains("sampleprivate"));
    assert_eq!(protected["coverage"]["missingTerms"], json!(["词2"]));
    assert_eq!(protected["items"][0]["matchedTerms"], json!(["词1"]));
    let split = c.search("雨季 bearer sampleprivate");
    assert!(!split.to_string().contains("sampleprivate"));
    let long = c.search(&format!("雨季 {}", "星".repeat(210)));
    assert_eq!(long["coverage"]["missingTerms"], json!(["词2"]));
    assert_eq!(long["items"][0]["matchedTerms"], json!(["雨季"]));
}

#[test]
fn brief_keeps_latest_per_category_and_never_crosses_project_boundaries() {
    let mut c = Client::new();
    let project = "greenhouse";
    for (title, cat, day) in [
        ("记录新目标", "project", 3),
        ("使用新规则", "decision", 5),
        ("测量结果", "outcome", 6),
        ("后续安排", "plan", 7),
        ("旧规则回填", "decision", 1),
        ("待复核经验", "lesson", 2),
    ] {
        c.call("memory_save",json!({"project":project,"title":title,"content":format!("{title}的摘要。"),"category":cat,"pinned":day==1,"occurredOn":format!("2026-05-{day:02}")}));
    }
    c.note("未归属", "全局信息");
    c.call("memory_save",json!({"project":"greenhouse-2","title":"另一个项目","category":"outcome","content":"其他资料"}));
    c.call(
        "memory_save",
        json!({"project":project,"title":"外部来源","content":"外部方法","kind":"article"}),
    );
    let brief = c.call(
        "memory_list",
        json!({"project":"ＧｒｅｅｎＨＯＵＳＥ","brief":true}),
    );
    assert_eq!(brief["brief"], true);
    assert_eq!(brief["nextOffset"], 4);
    assert_eq!(brief["items"][1]["categoryTotal"], 2);
    assert!(brief["items"][0].get("categoryTotal").is_none());
    let decisions = c.call(
        "memory_list",
        json!({"project":project,"category":"decision"}),
    );
    assert_eq!(decisions["items"].as_array().unwrap().len(), 2);
    assert_eq!(decisions["items"][0]["slug"], "旧规则回填");
    let expected = ["记录新目标", "使用新规则", "测量结果", "后续安排"];
    for (item, title) in brief["items"].as_array().unwrap().iter().zip(expected) {
        assert_eq!(item["slug"], title);
        assert_eq!(item["project"], project);
        assert!(item["summary"].as_str().unwrap().contains(title));
    }
    let rest = c.call(
        "memory_list",
        json!({"project":project,"brief":true,"offset":4}),
    );
    assert_eq!(rest["items"].as_array().unwrap().len(), 1);
    assert_eq!(rest["items"][0]["slug"], "待复核经验");
    assert!(rest["nextOffset"].is_null());
    let missing = c.call("memory_list", json!({"project":"none","brief":true}));
    assert!(missing["hint"].is_string() && missing["items"] == json!([]));
    let normal = c.call("memory_list", json!({"project":project}));
    assert_eq!(normal["items"][0]["slug"], "旧规则回填");
    assert!(normal["items"][0].get("categoryTotal").is_none());
    assert!(normal.get("brief").is_none());
    for args in [
        json!({"brief":true}),
        json!({"brief":true,"project":"  "}),
        json!({"brief":true,"project":project,"kind":"article"}),
        json!({"brief":"false","project":project}),
    ] {
        assert!(c.invoke("memory_list", args).is_err());
    }
    assert!(c
        .invoke("memory_search", json!({"query":"旧规则","brief":true}))
        .is_err());
    assert!(Access::default()
        .call(
            &c.store,
            "memory_list",
            json!({"brief":true,"project":project})
        )
        .is_err());
}
