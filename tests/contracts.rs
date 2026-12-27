use memoquay::{Access, HistoryQuery, Link, Mcp, Query, Save, Store};
use serde_json::{json, Value};
use std::fs;

fn access() -> Access {
    Access {
        history: true,
        write: true,
        ..Default::default()
    }
}

#[test]
fn directory_and_text_have_independent_cursors() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::isolated(tmp.path()).unwrap();
    for i in 0..125 {
        fs::write(
            tmp.path().join(format!("item-{i}.md")),
            format!("---\ntitle: 第{i}项\nproject: 项目{i}\n---\n中文资料🌿"),
        )
        .unwrap();
    }
    let full = store.library("", false, false).unwrap();
    let call = |v| access().call(&store, "memory_library", v).unwrap();
    let start = call(json!({"limit": 13}));
    let rest = call(
        json!({"offset": start["nextOffset"], "limit": 20000, "pageOffset":start["nextPageOffset"]}),
    );
    assert_eq!(start["pages"].as_array().unwrap().len(), 120);
    assert_eq!(start["pageCount"], full.pages.len());
    assert_eq!(start["nextPageOffset"], 120);
    assert!(rest["nextPageOffset"].is_null());
    assert!(rest["nextOffset"].is_null());
    let pages: Vec<_> = [&start, &rest]
        .iter()
        .flat_map(|v| v["pages"].as_array().unwrap())
        .collect();
    assert_eq!(json!(pages), json!(full.pages));
    assert_eq!(
        format!(
            "{}{}",
            start["markdown"].as_str().unwrap(),
            rest["markdown"].as_str().unwrap()
        ),
        full.markdown
    );
    assert_eq!(call(json!({"pageOffset": 1_000_000}))["pages"], json!([]));
}

#[test]
fn history_has_stable_pages_and_revocation_cannot_select_another_source() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::profile(tmp.path().join("profile")).unwrap();
    let root = tmp.path().join("sessions");
    fs::create_dir(&root).unwrap();
    let mut log = format!(
        "{}\n",
        json!({"type":"session_meta","payload":{"cwd":tmp.path(),"id":"sample"}})
    );
    for i in 0..51 {
        log.push_str(&format!("{}\n",json!({"type":"response_item","payload":{"type":"message","role":"user","content":format!("项目复查第{i}条")}})));
    }
    fs::write(root.join("sample.jsonl"), log).unwrap();
    let link = || Link {
        root: Some(root.clone()),
        provider: "codex".into(),
        project: tmp.path().to_str().unwrap().into(),
    };
    let linked = store.sync(Some(link()), None).unwrap();
    let id = &linked.sources[0].id;
    assert!(store.sync(Some(link()), Some(id)).is_err());
    let call = |v| access().call(&store, "memory_history", v);
    let first = call(json!({"query":"项目", "limit":50})).unwrap();
    let next = call(json!({"query":"项目", "offset":first["nextOffset"],"limit":1})).unwrap();
    assert_eq!(first["nextOffset"], 50);
    assert_eq!(next["items"].as_array().unwrap().len(), 1);
    assert_eq!(next["items"][0]["text"], "项目复查第0条");
    assert!(next["nextOffset"].is_null());
    let around = &next["items"][0]["id"];
    assert!(call(json!({"around":around,"role":"assistant"})).is_err());
    assert!(call(json!({"around":around,"offset":5})).is_err());
    assert_eq!(
        call(json!({"around":around,"limit":1})).unwrap()["items"][0]["id"],
        *around
    );
    assert_eq!(store.history(&HistoryQuery::default()).unwrap().len(), 10);
    assert_eq!(store.sync(None, Some(id)).unwrap().removed, 51);
    assert_eq!(call(json!({})).unwrap()["items"], json!([]));
}

#[test]
fn normalized_tags_apply_to_search_and_listing_before_pagination() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::isolated(tmp.path()).unwrap();
    for tag in ["ＣＡＦÉ", "Cafe\u{301}", "other"] {
        store
            .save(Save {
                title: "研讨".into(),
                content: "决议记录".into(),
                tags: Some(vec![tag.into()]),
                ..Default::default()
            })
            .unwrap();
    }
    for query in ["", "决议"] {
        let mut q = Query {
            tag: Some("café".into()),
            limit: Some(1),
            query: query.into(),
            ..Default::default()
        };
        let p = store.query(&q).unwrap();
        assert_eq!(p.next_offset, Some(1));
        q.offset = p.next_offset;
        let next = store.query(&q).unwrap();
        assert_eq!(next.next_offset, None);
        assert_ne!(p.items[0].slug, next.items[0].slug);
    }
}

#[test]
fn malformed_tool_inputs_never_change_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::isolated(tmp.path()).unwrap();
    for (name, args) in [
        ("memory_list", json!({"query":""})),
        ("memory_list", json!({"limit":101})),
        ("memory_list", json!({"kind":"unknown"})),
        ("memory_search", json!({"query":"记忆","limit":0})),
        (
            "memory_search",
            json!({"query":"记忆","category":"invalid"}),
        ),
        ("memory_history", json!({"provider":"unknown"})),
        ("memory_history", json!({"role":"system"})),
        ("memory_history", json!({"limit":51})),
        ("memory_year", json!({"year":2026, "limit":20001})),
        ("memory_library", json!({"limit":0})),
        (
            "memory_save",
            json!({"title":"test","content":"test","tags":vec!["tag";33]}),
        ),
        (
            "memory_save",
            json!({"title":"test","content":"test","kind":"article","category":"outcome"}),
        ),
    ] {
        assert!(
            access().call(&store, name, args.clone()).is_err(),
            "{name} accepted {args}"
        );
    }
    assert_eq!(store.inspect(false).unwrap().memories, 0);
}

#[test]
fn mcp_initialization_and_capabilities_are_enforced_per_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::profile(tmp.path().join("unused")).unwrap();
    let mut mcp = Mcp::default();
    let mut respond = |value: Value| mcp.respond(&store, &Access::default(), value);
    let list = json!({"jsonrpc":"2.0","id":"q","method":"tools/list"});
    assert_eq!(respond(list.clone()).unwrap()["error"]["code"], -32002);
    assert_eq!(
        respond(json!({"jsonrpc":"2.0","method":"ping","id":1})).unwrap()["result"],
        json!({})
    );
    assert_eq!(
        respond(json!({"jsonrpc":"2.0","method":"initialize","id":2,"params":{}})).unwrap()
            ["error"]["code"],
        -32602
    );
    assert_eq!(respond(json!({"jsonrpc":"2.0","method":"initialize","id":3,"params":{"protocolVersion":"2099-01-01"}})).unwrap()["result"]["protocolVersion"],"2025-11-25");
    assert_eq!(respond(list.clone()).unwrap()["error"]["code"], -32002);
    assert!(respond(json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    let tools = respond(list).unwrap();
    assert_eq!(tools["id"], "q");
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 6);
    assert_eq!(
        respond(json!({"jsonrpc":"2.0","method":"unavailable","id":"q"})).unwrap()["error"]["code"],
        -32601
    );
    assert!(!store.root().exists());
}

#[test]
fn contextual_hints_reserve_space_for_relevance_and_skip_unrelated_notes() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path()).unwrap();
    store
        .save(Save {
            title: "无关的最近记录".into(),
            content: "审核图片分辨率".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(store.context("库存盘点", false).unwrap().index.is_empty());
    for i in 0..7 {
        store
            .save(Save {
                title: format!("置顶{i}"),
                content: "常用偏好".repeat(60),
                pinned: Some(true),
                ..Default::default()
            })
            .unwrap();
    }
    store
        .save(Save {
            title: "业务规则".into(),
            content: format!("{}库存盘点需双人复核", "很长的前文。".repeat(500)),
            ..Default::default()
        })
        .unwrap();
    let index = store.context("库存盘点", false).unwrap().index;
    assert!(index.contains("库存盘点需双人复核") && !index.contains("无关的最近记录"));
    assert_eq!(index.matches('★').count(), 2);
    assert!(index.chars().count() <= 720);
    assert!(store.context("", false).unwrap().index.chars().count() <= 720);
}

#[test]
fn conversational_fillers_do_not_outvote_a_specific_intent() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path()).unwrap();
    let memo = Save {
        title: "触达真实用户".into(),
        kind: Some("article".into()),
        tags: Some(vec!["宣传".into(), "冷启动".into(), "首批用户".into()]),
        content: "面向用户的产品应优先找到真实需求。我想了解用户的使用习惯。".into(),
        ..Default::default()
    };
    store.save(memo).unwrap();
    store
        .save(Save {
            title: "更新产品图标".into(),
            content: "核对图标大小与格式".into(),
            ..Default::default()
        })
        .unwrap();
    let find = |phrase: &str| {
        store
            .query(&Query {
                query: phrase.into(),
                ..Default::default()
            })
            .unwrap()
            .items
            .into_iter()
            .map(|m| m.slug)
            .collect::<Vec<_>>()
    };
    assert_eq!(find("我的产品图标大小"), ["更新产品图标"]);
    assert_eq!(
        find("我想要宣传我的新产品，应该怎么做？")[0],
        "触达真实用户"
    );
    assert_eq!(find("首批用户"), ["触达真实用户"]);
    assert!(!find("的").is_empty());
    assert!(find("我的项目预算").is_empty());
    assert!(find("how should I restore my database").is_empty());
}
