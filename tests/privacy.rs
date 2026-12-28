use memoquay::{Access, HistoryQuery, Link, Store};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn history_and_summaries_mask_quoted_secrets_without_losing_technical_terms() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("sessions");
    fs::create_dir(&root).unwrap();
    let source = root.join("history.jsonl");
    let sample = "Tokenizer design\npassword=\"sample only word\"\nAuthorization: Basic sampleOnlyAuth\nCookie: first=one; second=two\n我的令牌是'例子 321'，继续讨论";
    let entry = json!({"type":"user","timestamp":"2026-02-01T12:00:00Z","cwd":tmp.path(),"sessionId":"session","message":{"role":"user","content":sample}});
    fs::write(&source, entry.to_string()).unwrap();
    let store = Store::profile(tmp.path().join("store")).unwrap();
    let link = Link {
        provider: "claude".into(),
        root: Some(root),
        project: tmp.path().to_str().unwrap().into(),
    };
    let added = store.sync(Some(link), None).unwrap();
    let row = store.history(&HistoryQuery::default()).unwrap().remove(0);
    assert!(row.text.contains("Tokenizer design"));
    for s in [
        "sample only",
        "word",
        "sampleOnlyAuth",
        "first=one",
        "second=two",
        "321",
    ] {
        assert!(!row.text.contains(s), "{s}");
    }
    assert!(row.text.contains("继续讨论"));
    let with_history = Access {
        history: true,
        ..Default::default()
    };
    let year = json!({"year":2026});
    assert!(with_history
        .call(&store, "memory_year", year.clone())
        .unwrap()["markdown"]
        .as_str()
        .unwrap()
        .contains("会话"));
    let local = Access::default().call(&store, "memory_year", year).unwrap();
    assert!(local["markdown"].as_str().unwrap().contains("没有可用记录"));
    store.sync(None, Some(&added.sources[0].id)).unwrap();
    assert_eq!(fs::read_to_string(source).unwrap(), entry.to_string());
    assert!(!store.root().join("个人知识库/年度/2026.md").exists());
}

#[test]
fn schema_discovery_does_not_open_a_store_and_cli_context_accepts_only_objects() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let command = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_memoquay"));
        c.env("MEMOQUAY_HOME", &home).env_remove("MEMOQUAY_DIR");
        c
    };
    let dir = tmp.path().to_str().unwrap();
    for (args, count) in [
        (vec!["tools"], 6),
        (vec!["tools", "--write"], 8),
        (vec!["tools", "--history"], 7),
        (
            vec!["tools", "--write", "--history", "--allow-import", dir],
            10,
        ),
    ] {
        let out = command().args(args).output().unwrap();
        assert!(out.status.success());
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["tools"].as_array().unwrap().len(), count);
        assert!(json["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["inputSchema"]["additionalProperties"] == false));
    }
    assert!(!command()
        .args(["mcp", "--allow-import", dir])
        .stdin(Stdio::null())
        .output()
        .unwrap()
        .status
        .success());
    assert!(!home.exists());
    for (data, ok) in [
        ("[]", false),
        ("{\"query\":5}", false),
        ("{\"other\":true}", false),
        ("\u{feff}{\"query\":\"测试\"}", true),
    ] {
        let mut p = command()
            .args(["call", "memory_context"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(data.as_bytes()).unwrap();
        let result = p.wait_with_output().unwrap();
        assert_eq!(result.status.success(), ok, "{data}");
        if ok {
            let out: Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(out["index"], "");
            assert_eq!(out["hasHistory"], false);
        } else {
            assert!(result.stdout.is_empty());
        }
    }
}

#[cfg(unix)]
#[test]
fn new_unix_libraries_are_private_and_links_do_not_leave_the_import_root() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::profile(tmp.path().join("profile")).unwrap();
    store.inspect(false).unwrap();
    store.sync(None, None).unwrap();
    for path in [
        tmp.path().join("profile"),
        store.root().to_owned(),
        store.root().join(".catalog.sqlite"),
        store.root().join(".history.sqlite"),
    ] {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    }
    let inbox = tmp.path().join("inbox");
    fs::create_dir(&inbox).unwrap();
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("note.txt"), "outside data").unwrap();
    symlink(&outside, inbox.join("via")).unwrap();
    symlink(outside.join("note.txt"), inbox.join("direct.txt")).unwrap();
    let access = Access {
        write: true,
        import_roots: vec![inbox.clone()],
        ..Default::default()
    };
    for name in ["direct.txt", "via/note.txt"] {
        assert!(access
            .call(&store, "memory_import", json!({"path":inbox.join(name)}))
            .is_err());
    }
    assert_eq!(store.inspect(false).unwrap().memories, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn both_indexes_work_through_macos_temporary_directory_aliases() {
    let tmp = tempfile::tempdir_in("/tmp").unwrap();
    let store = Store::isolated(tmp.path()).unwrap();
    store.inspect(false).unwrap();
    store.sync(None, None).unwrap();
    let physical = Store::isolated(fs::canonicalize(tmp.path()).unwrap()).unwrap();
    assert_eq!(physical.inspect(false).unwrap().memories, 0);
    assert!(physical.sources().unwrap().is_empty());
    for file in [".catalog.sqlite", ".history.sqlite"] {
        assert!(physical.root().join(file).metadata().unwrap().len() > 0);
    }
}

#[cfg(unix)]
#[test]
fn sqlite_rejects_user_aliases_and_linked_database_files() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real");
    let alias = tmp.path().join("alias");
    fs::create_dir(&real).unwrap();
    symlink(&real, &alias).unwrap();
    let redirected = Store::isolated(alias.join("notes")).unwrap();
    assert!(redirected.inspect(false).is_err());
    assert!(redirected.sync(None, None).is_err());

    let target = real.join("untouched");
    fs::write(&target, b"original").unwrap();
    for db in [".catalog.sqlite", ".history.sqlite"] {
        for suffix in ["", "-journal", "-wal", "-shm"] {
            let dir = tempfile::tempdir_in(tmp.path()).unwrap();
            let store = Store::isolated(dir.path()).unwrap();
            symlink(&target, dir.path().join(format!("{db}{suffix}"))).unwrap();
            if db == ".catalog.sqlite" {
                assert!(store.inspect(false).is_err());
            } else {
                assert!(store.sync(None, None).is_err());
            }
            assert_eq!(fs::read(&target).unwrap(), b"original");
        }
    }
}
