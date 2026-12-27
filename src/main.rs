use memoquay::{parse_failure, Access, Link, Mcp, McpOptions, Result, Store};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env,
    io::{self, BufRead, IsTerminal, Read, Write},
    path::PathBuf,
};

const MAX: u64 = 20 * 1024 * 1024;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn emit(value: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &value).map_err(err)?;
    out.write_all(b"\n").and_then(|_| out.flush()).map_err(err)
}

fn serve(store: &Store, access: &Access, mut server: Mcp) -> Result<()> {
    let mut input = io::stdin().lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if (&mut input)
            .take(MAX + 1)
            .read_until(b'\n', &mut buf)
            .map_err(err)?
            == 0
        {
            return Ok(());
        }
        if buf.len() as u64 > MAX {
            if !buf.ends_with(b"\n") {
                input.skip_until(b'\n').map_err(err)?;
            }
            emit(parse_failure())?;
            continue;
        }
        if buf.iter().all(|b| b.is_ascii_whitespace()) {
            continue;
        }
        match serde_json::from_slice(&buf) {
            Ok(value) => {
                if let Some(result) = server.respond(store, access, value) {
                    emit(result)?;
                }
            }
            Err(_) => emit(parse_failure())?,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContextRequest {
    #[serde(default)]
    query: String,
}

fn args() -> Result<Value> {
    if io::stdin().is_terminal() {
        return Ok(json!({}));
    }
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > MAX {
        return Err("输入超过 20 MiB".into());
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(bytes).map_err(err)
}

fn run() -> Result<()> {
    let mut list = env::args().skip(1);
    let command = list.next().unwrap_or_else(|| "help".into());
    if matches!(command.as_str(), "--version" | "-V") {
        println!("MemoQuay {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if matches!(command.as_str(), "help" | "--help" | "-h") {
        println!(
            "MemoQuay {} · Local memory for people and AI agents\n\n\
             memoquay mcp [--compact] [--allow-save | --write] [--history] [--allow-import DIR]\n\
             memoquay tools [--compact] [--allow-save | --write] [--history] [--allow-import DIR]\n\
             memoquay call TOOL [--history] [--allow-import DIR] < args.json\n\
             memoquay inspect | reindex | organize | history-list | history-sync\n\
             memoquay history-link < link.json | history-unlink ID\n\n\
             mcp and tools default to read-only. call can change notes.\n\
             --allow-save permits saving without deletion or file import.\n\
             --compact enables small previews, passage offsets and exact edits.\n\
             call memory_context returns a compact note index for local applications.\n\
             MEMOQUAY_HOME selects a profile (default ~/.memoquay).\n\
             MEMOQUAY_DIR selects an isolated memory directory and takes precedence.",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    let name = if matches!(command.as_str(), "call" | "history-unlink") {
        list.next().ok_or("缺少工具名或来源标识")?
    } else {
        String::new()
    };
    let mut access = Access {
        write: command == "call",
        ..Default::default()
    };
    let mut options = McpOptions::default();
    while let Some(arg) = list.next() {
        if !matches!(command.as_str(), "mcp" | "call" | "tools") {
            return Err(format!("不支持参数 {arg}"));
        }
        match arg.as_str() {
            "--compact" if command != "call" => options.compact = true,
            "--allow-save" if command != "call" => options.allow_save = true,
            "--write" => access.write = true,
            "--history" => access.history = true,
            "--allow-import" => access
                .import_roots
                .push(PathBuf::from(list.next().ok_or("缺少文件授权目录")?)),
            _ => return Err(format!("未知参数 {arg}")),
        }
    }
    if options.allow_save && (access.write || !access.import_roots.is_empty()) {
        return Err("--allow-save 不能与 --write 或 --allow-import 同用".into());
    }
    access.validate()?;
    let server = Mcp::new(options);
    if command == "tools" {
        return emit(json!({"tools":server.tools(&access)}));
    }
    let store = Store::from_env()?;
    let value = match command.as_str() {
        "mcp" => return serve(&store, &access, server),
        "inspect" | "reindex" => json!(store.inspect(command == "reindex")?),
        "organize" => json!(store.library("", true, true)?),
        "history-list" => json!(store.sources()?),
        "history-link" => json!(store.sync(
            Some(serde_json::from_value::<Link>(args()?).map_err(err)?),
            None
        )?),
        "history-unlink" => json!(store.sync(None, Some(&name))?),
        "history-sync" => json!(store.sync(None, None)?),
        "call" if name == "memory_context" => {
            let data = args()?;
            if !data.is_object() {
                return Err("工具参数应为 JSON 对象".into());
            }
            let req: ContextRequest = serde_json::from_value(data).map_err(err)?;
            json!(store.context(&req.query, access.history)?)
        }
        "call" => access.call(&store, &name, args()?)?,
        _ => return Err("未知操作，请运行 memoquay --help".into()),
    };
    emit(value)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
