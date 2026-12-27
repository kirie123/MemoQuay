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
