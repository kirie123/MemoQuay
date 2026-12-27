use memoquay::Store;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn rpc(id: usize, name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}})
}

fn serve(home: &Path, args: &[&str], requests: Vec<Value>) -> Vec<Value> {
    let mut p = Command::new(env!("CARGO_BIN_EXE_memoquay"))
        .arg("mcp")
        .args(args)
        .env("MEMOQUAY_HOME", home)
        .env_remove("MEMOQUAY_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = p.stdin.take().unwrap();
        writeln!(input, "bad-json").unwrap();
        for request in [
            json!({"jsonrpc":"2.0","method":"initialize","id":0,"params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"integration","version":"1"},"capabilities":{}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","method":"tools/list","id":1}),
        ].into_iter().chain(requests){
            writeln!(input,"{request}").unwrap();
        }
    }
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    let rows = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows[0]["error"]["code"], -32700);
    assert_eq!(rows[1]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(rows[1]["result"]["serverInfo"]["name"], "memoquay");
    assert_eq!(rows[2]["id"], 1);
    rows
}

fn data(v: &Value) -> Value {
    assert_eq!(v["result"]["isError"], false, "{v}");
    serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn real_stdio_permissions_crud_media_and_library() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("个人测试");
    let inbox = temp.path().join("inbox");
    fs::create_dir(&inbox).unwrap();
    let img = inbox.join("蓝天.png");
    image::RgbImage::from_pixel(60, 32, image::Rgb([12, 24, 200]))
        .save(&img)
        .unwrap();
    let args = ["--write", "--allow-import", inbox.to_str().unwrap()];
    let rows = serve(
        &root,
        &args,
        vec![
            rpc(
                2,
                "memory_save",
                json!({"title":"个人目标","content":"我计划学习统计学","occurredOn":"2026-02-01","project":"学习"}),
            ),
            rpc(3, "memory_search", json!({"query":"统计学"})),
            rpc(4, "memory_read", json!({"slug":"个人目标"})),
            rpc(5, "memory_import", json!({"path":img})),
            rpc(6, "memory_image", json!({"slug":"蓝天"})),
            rpc(7, "memory_year", json!({"year":2026})),
            rpc(8, "memory_library", json!({})),
            rpc(
                9,
                "memory_save",
                json!({"slug":"../outside","title":"x","content":"y"}),
            ),
            rpc(10, "memory_history", json!({})),
            rpc(
                11,
                "memory_import",
                json!({"path":root.join("memory/个人目标.md")}),
            ),
        ],
    );
    assert_eq!(rows.len(), 13);
    let revision = data(&rows[3])["revision"].clone();
    assert_eq!(data(&rows[4])["items"][0]["slug"], "个人目标");
    assert_eq!(data(&rows[5])["content"], "我计划学习统计学");
    assert_eq!(data(&rows[6])["kind"], "image");
    assert_eq!(rows[7]["result"]["content"][0]["type"], "image");
    assert!(data(&rows[8])["markdown"]
        .as_str()
        .unwrap()
        .contains("目标与计划"));
    assert!(data(&rows[9])["markdown"]
        .as_str()
        .unwrap()
        .contains("个人知识库"));
    assert_eq!(rows[10]["result"]["isError"], true);
    assert_eq!(rows[11]["error"]["code"], -32602);
    assert_eq!(rows[12]["result"]["isError"], true);
    let ro = serve(
        &root,
        &[],
        vec![
            rpc(
                2,
                "memory_delete",
                json!({"slug":"个人目标","revision":revision}),
            ),
            rpc(3, "memory_list", json!({"kind":"note"})),
        ],
    );
    assert_eq!(ro[3]["error"]["code"], -32602);
    assert_eq!(data(&ro[4])["items"][0]["revision"], revision);
    let store = Store::profile(&root).unwrap();
    assert_eq!(store.read("个人目标").unwrap().meta.revision, revision);
    let rw = serve(
        &root,
        &args,
        vec![rpc(
            2,
            "memory_delete",
            json!({"slug":"个人目标","revision":revision}),
        )],
    );
    assert_eq!(data(&rw[3])["deleted"], true);
    assert!(store.read("个人目标").is_err());
}

#[test]
fn standalone_cli_uses_its_own_profile_and_explicit_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = env!("CARGO_BIN_EXE_memoquay");
    let fresh = || {
        let mut command = Command::new(app);
        command
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env_remove("MEMOQUAY_HOME")
            .env_remove("MEMOQUAY_DIR");
        command
    };
    let help = fresh().arg("--help").output().unwrap();
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(help.status.success() && text.contains("memoquay mcp"));
    assert!(text.contains("MEMOQUAY_HOME") && text.contains("MEMOQUAY_DIR"));
    let version = fresh().arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        concat!("MemoQuay ", env!("CARGO_PKG_VERSION"))
    );
    assert!(!root.join(".memoquay").exists());
    let mut child = fresh()
        .args(["call", "memory_save"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"title":"测试条目","content":"本机资料"})
    )
    .unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    assert!(root.join(".memoquay/memory/测试条目.md").is_file());
    let other = root.join("单独 资料");
    let query = fresh()
        .env("MEMOQUAY_HOME", &other)
        .args(["call", "memory_list"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(query.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&query.stdout).unwrap()["items"],
        json!([])
    );
    assert!(other.join("memory").is_dir());
    let invalid = fresh()
        .env("MEMOQUAY_HOME", "relative-path")
        .arg("inspect")
        .output()
        .unwrap();
    assert!(!invalid.status.success());
}

#[test]
fn simultaneous_cli_processes_are_isolated_from_the_real_profile() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("profile");
    let expert = temp.path().join("专属 记忆");
    let children = (0..6)
        .map(|i| {
            let mut p = Command::new(env!("CARGO_BIN_EXE_memoquay"))
                .args(["call", "memory_save"])
                .env("MEMOQUAY_HOME", &profile)
                .env("MEMOQUAY_DIR", &expert)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            writeln!(
                p.stdin.take().unwrap(),
                "{}",
                json!({"title":"同名","content":format!("记录{i}")})
            )
            .unwrap();
            p
        })
        .collect::<Vec<_>>();
    for p in children {
        let out = p.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(
        Store::isolated(expert)
            .unwrap()
            .inspect(false)
            .unwrap()
            .memories,
        6
    );
    assert!(!profile.exists());
}

#[test]
fn save_only_is_enforced_on_the_wire_and_cannot_be_widened_by_flags() {
    let dir = tempfile::tempdir().unwrap();
    let flags = ["--compact", "--allow-save"];
    let rows = serve(
        dir.path(),
        &flags,
        vec![
            rpc(
                2,
                "memory_save",
                json!({"title":"测试指引","content":"问到上次安排时先看日历。"}),
            ),
            rpc(
                3,
                "memory_delete",
                json!({"slug":"测试指引","revision":"invalid"}),
            ),
            rpc(4, "memory_history", json!({})),
            rpc(5, "memory_import", json!({"path":"nope"})),
            rpc(6, "memory_search", json!({"query":"上次安排"})),
        ],
    );
    let guidance = rows[1]["result"]["instructions"].as_str().unwrap();
    assert!(guidance.contains("memory_search") && guidance.contains("without asking"));
    assert!(guidance.chars().count() <= 512 && !guidance.contains("日历"));
    let tools = rows[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 7);
    assert_eq!(
        tools
            .iter()
            .filter(|t| t["annotations"]["readOnlyHint"] == false)
            .count(),
        1
    );
    let save = tools.iter().find(|t| t["name"] == "memory_save").unwrap();
    let fields = &save["inputSchema"]["properties"];
    assert!(fields["source"]["description"]
        .as_str()
        .unwrap()
        .contains("HTTP"));
    assert!(fields["tags"]["description"]
        .as_str()
        .unwrap()
        .contains("同义词"));
    assert_eq!(fields["tags"]["items"]["maxLength"], 80);
    assert_eq!(fields["content"]["type"], "string");
    assert_eq!(data(&rows[3]).as_object().unwrap().len(), 2);
    for denied in &rows[4..7] {
        assert_eq!(denied["error"]["code"], -32602);
    }
    let hit = data(&rows[7]);
    assert_eq!(hit["items"][0]["slug"], "测试指引");
    assert!(hit["items"][0].get("revision").is_none());
    let ro = serve(
        dir.path(),
        &["--compact"],
        vec![rpc(
            2,
            "memory_save",
            json!({"title":"拒绝","content":"失败"}),
        )],
    );
    assert_eq!(ro[3]["error"]["code"], -32602);
    assert!(!ro[1]["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("without asking"));
    for args in [
        vec!["tools", "--allow-save", "--write"],
        vec!["mcp", "--write", "--allow-save"],
        vec![
            "tools",
            "--allow-save",
            "--allow-import",
            dir.path().to_str().unwrap(),
        ],
        vec!["call", "memory_delete", "--allow-save"],
    ] {
        assert!(
            !Command::new(env!("CARGO_BIN_EXE_memoquay"))
                .args(&args)
                .env("MEMOQUAY_HOME", dir.path())
                .env_remove("MEMOQUAY_DIR")
                .output()
                .unwrap()
                .status
                .success(),
            "{args:?}"
        );
    }
}

#[test]
fn jump_to_a_late_hit_edit_exactly_one_passage_and_reject_stale_reads() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path()).unwrap();
    let body = format!(
        "{}约定首批交付日期是周五🌿。{}aaa",
        "第一行多字节🌿\n下一行。\n".repeat(455),
        "尾声".repeat(1550)
    );
    let saved = store
        .save(memoquay::Save {
            title: "交付说明".into(),
            content: body.clone(),
            tags: Some(vec!["排产".into()]),
            ..Default::default()
        })
        .unwrap();
    let flags = ["--compact", "--allow-save"];
    let results = serve(
        dir.path(),
        &flags,
        vec![
            rpc(2, "memory_search", json!({"query":"首批交付日期"})),
            rpc(3, "memory_read", json!({"slug":"交付说明"})),
            rpc(4, "memory_read", json!({"slug":"交付说明","limit":20000})),
        ],
    );
    let hit = &data(&results[3])["items"][0];
    let offset = hit["readOffset"].as_u64().unwrap() as usize;
    assert!(offset > 4000);
    assert!(hit["excerpt"].as_str().unwrap().contains("首批交付日期"));
    assert_eq!(data(&results[4])["nextOffset"], 1200);
    assert_eq!(data(&results[5])["nextOffset"], 2400);
    let revision = saved.meta.revision;
    let read = json!({"slug":"交付说明","offset":offset,"revision":revision});
    let patch =
        |old: &str| json!({"slug":"交付说明","replace":old,"content":"周四🌿","revision":revision});
    let rows = serve(
        dir.path(),
        &flags,
        vec![
            rpc(2, "memory_read", read.clone()),
            rpc(3, "memory_save", patch("aa")),
            rpc(4, "memory_save", patch("不存在的原文")),
            rpc(5, "memory_save", patch("周五🌿")),
            rpc(6, "memory_save", patch("周四🌿")),
            rpc(7, "memory_read", read),
        ],
    );
    let passage = data(&rows[3]);
    let text = passage["content"].as_str().unwrap();
    assert_eq!(
        text,
        body.chars().skip(offset).take(1200).collect::<String>()
    );
    assert!(text.contains("首批交付日期"));
    assert_eq!(passage["nextOffset"], offset + 1200);
    assert_eq!(passage["revision"], revision);
    assert!(passage.get("tags").is_none());
    for i in [4, 5, 7, 8] {
        assert_eq!(rows[i]["result"]["isError"], true);
    }
    assert_ne!(data(&rows[6])["revision"], revision);
    let actual = store.read("交付说明").unwrap();
    assert_eq!(actual.content, body.replace("周五🌿", "周四🌿"));
    assert_eq!(actual.meta.tags, ["排产"]);
}

#[test]
fn compact_results_are_bounded_and_paginate_without_dropping_items() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::profile(dir.path()).unwrap();
    fs::create_dir_all(store.root()).unwrap();
    for i in 0..19 {
        fs::write(
            store.root().join(format!("entry-{i}.md")),
            format!(
                "---\ntitle: {i}{}\nproject: 示例项目{i}\n---\n关键短语{}",
                "文".repeat(70),
                "文字🌿".repeat(80)
            ),
        )
        .unwrap();
    }
    let all = store
        .query(&memoquay::Query {
            query: "关键短语".into(),
            ..Default::default()
        })
        .unwrap();
    let flags = ["--compact"];
    let request =
        |name: &str, args: Value| data(&serve(dir.path(), &flags, vec![rpc(2, name, args)])[3]);
    let list = request("memory_list", json!({}));
    assert_eq!(list["items"].as_array().unwrap().len(), 4);
    assert_eq!(list["nextOffset"], 4);
    let empty = request("memory_search", json!({"query":"从未出现的字词"}));
    assert_eq!(empty, json!({"items":[],"nextOffset":null}));
    let mut slugs = vec![];
    loop {
        let page = request(
            "memory_search",
            json!({"query":"关键短语","limit":100,"offset":slugs.len()}),
        );
        assert!(page["items"].to_string().len() <= 4097);
        let items = page["items"].as_array().unwrap();
        assert!(!items.is_empty() && items.len() < 8);
        for item in items {
            assert!(item.get("summary").is_none() && item.get("source").is_none());
            slugs.push(item["slug"].as_str().unwrap().to_owned());
        }
        if page["nextOffset"].is_null() {
            break;
        }
        assert_eq!(page["nextOffset"], slugs.len());
        assert!(slugs.len() < 20);
    }
    assert_eq!(
        slugs,
        all.items.into_iter().map(|m| m.slug).collect::<Vec<_>>()
    );
    let full = store.library("", false, false).unwrap();
    let start = request("memory_library", json!({"limit":13}));
    assert_eq!(start["nextOffset"], 13);
    assert_eq!(start["nextPageOffset"], 12);
    let more = request("memory_library", json!({"offset":13}));
    assert!(more.get("pages").is_none());
    let mut pages = start["pages"].as_array().unwrap().clone();
    loop {
        let page = request("memory_library", json!({"pageOffset":pages.len()}));
        assert!(page.get("markdown").is_none());
        pages.extend_from_slice(page["pages"].as_array().unwrap());
        if page["nextPageOffset"].is_null() {
            break;
        }
        assert_eq!(page["nextPageOffset"], pages.len());
        assert!(pages.len() <= full.pages.len());
    }
    assert_eq!(json!(pages), json!(full.pages));
    let year = request("memory_year", json!({"year":2026}));
    assert!(year.get("pages").is_none() && year.get("markdown").is_some());
}

#[test]
fn explicitly_allowed_history_uses_a_separate_text_cursor() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("isolated");
    let store = Store::profile(&home).unwrap();
    let sessions = temp.path().join("sessions");
    fs::create_dir(&sessions).unwrap();
    let body = format!("会议安排{}结束", "🌿下周安排".repeat(390));
    let meta = json!({"type":"session_meta","payload":{"cwd":temp.path(),"id":"sample"}});
    let line =
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":body}});
    fs::write(sessions.join("sample.jsonl"), format!("{meta}\n{line}\n")).unwrap();
    store
        .sync(
            Some(memoquay::Link {
                root: Some(sessions),
                provider: "codex".into(),
                project: temp.path().to_str().unwrap().into(),
            }),
            None,
        )
        .unwrap();
    let flags = ["--compact", "--history"];
    let hit = data(
        &serve(
            &home,
            &flags,
            vec![rpc(2, "memory_history", json!({"query":"会议安排"}))],
        )[3],
    );
    let id = &hit["items"][0]["id"];
    assert_eq!(hit["items"][0]["excerpt"], true);
    let rows = serve(
        &home,
        &flags,
        vec![
            rpc(3, "memory_history", json!({"around":id,"limit":1})),
            rpc(
                4,
                "memory_history",
                json!({"around":id,"limit":1,"textOffset":1200}),
            ),
            rpc(5, "memory_history", json!({"textOffset":1})),
        ],
    );
    let a = data(&rows[3]);
    let b = data(&rows[4]);
    assert_eq!(a["nextTextOffset"], 1200);
    assert!(b["nextTextOffset"].is_null());
    assert_eq!(
        format!(
            "{}{}",
            a["items"][0]["text"].as_str().unwrap(),
            b["items"][0]["text"].as_str().unwrap()
        ),
        body
    );
    assert_eq!(rows[5]["result"]["isError"], true);
    let closed = serve(
        &home,
        &["--compact", "--allow-save"],
        vec![rpc(2, "memory_history", json!({}))],
    );
    assert_eq!(closed[3]["error"]["code"], -32602);
}

#[test]
fn full_metadata_is_opt_in_and_previews_do_not_repeat_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::profile(temp.path()).unwrap();
    store
        .save(memoquay::Save {
            title: "记录样本".into(),
            content: "测试备忘。我的密码为OnlyInRaw-7823。".into(),
            tags: Some((1..=14).map(|i| format!("标签{i}")).collect()),
            ..Default::default()
        })
        .unwrap();
    let rows = serve(
        temp.path(),
        &["--compact"],
        vec![
            rpc(2, "memory_list", json!({})),
            rpc(3, "memory_search", json!({"query":"测试备忘"})),
            rpc(4, "memory_read", json!({"slug":"记录样本","limit":3})),
            rpc(
                5,
                "memory_read",
                json!({"slug":"记录样本","limit":3,"details":true}),
            ),
        ],
    );
    assert!(!data(&rows[3]).to_string().contains("OnlyInRaw-7823"));
    assert!(!data(&rows[4]).to_string().contains("OnlyInRaw-7823"));
    assert_eq!(data(&rows[5])["tags"].as_array().unwrap().len(), 8);
    assert_eq!(data(&rows[5])["tagCount"], 14);
    assert_eq!(data(&rows[6])["tags"].as_array().unwrap().len(), 14);
    assert_eq!(data(&rows[6])["content"], "测试备");
    assert_eq!(data(&rows[6])["nextOffset"], 3);
}
