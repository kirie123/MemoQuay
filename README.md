# MemoQuay · Local memory for AI agents

**English** · [Website (中文)](https://kirie123.github.io/MemoQuay/) · [简体中文 · 大模型长期记忆](README.zh-CN.md) · [Try the demo](#try-the-demo) · [MCP setup](#connect-an-assistant) · [Full guide](README.en.md) · [MIT](LICENSE)

**Why did we leave the final quote to a person?** When you switch from Codex to Claude Code, the next assistant can find the decision, the evidence behind it and the original note.

MemoQuay is a local-first memory library, CLI and MCP server. Share a Markdown knowledge base across AI assistants, search authorized chat history and review a project by date. Search and report generation work offline without an LLM, embeddings or an API key.

[![Three dated notes show why the sales lead signs off on quotes, what the pilot found and which questions remain open.](docs/decision-trail.svg)](docs/walkthrough.md)

The [fictional project](examples/personal_year.rs) includes a decision, a pilot result and a plan. Ask *“Did anyone pay for the pilot?”* and follow the links back to the source notes. They record a plan to ask about payment. A sale is still unverified.

## Install

Choose one way to install the native CLI and MCP server.

| Source | Install | Update in the same environment |
| --- | --- | --- |
| [PyPI](https://pypi.org/project/memoquay/) | `python -m pip install memoquay` | `python -m pip install --upgrade memoquay` |
| [crates.io](https://crates.io/crates/memoquay) | `cargo install memoquay --locked` | Repeat the install command |

The [wheels](https://pypi.org/project/memoquay/#files) require Python 3.9+ to install. They contain a compiled executable for Windows x64, Intel or Apple silicon Macs, and Linux x64 or ARM64 with glibc 2.28+. There is no Python import API. Cargo builds from source and requires Rust and a C toolchain.

Run `memoquay --version`. After an update, restart the assistant. If the executable path is unchanged, keep your existing MCP registration. [Update instructions and client configurations](docs/clients/README.md)

[Connect an assistant](#connect-an-assistant) to use your own notes. The optional demo below requires the source checkout.

## Try the demo

Use a recent stable Rust toolchain and a C compiler and linker for bundled SQLite. For Windows MSVC, install the C++ build tools and Windows SDK. The first build needs the dependencies pinned in `Cargo.lock`.

```sh
git clone https://github.com/kirie123/MemoQuay.git
cd MemoQuay
cargo build --release --locked
```

**macOS and Linux**

```sh
demo="$(mktemp -d)/demo-memory"
cargo run --release --locked --example personal_year -- "$demo"
```

**Windows PowerShell**

```powershell
$demo = Join-Path ([IO.Path]::GetTempPath()) ('memoquay-' + [guid]::NewGuid().ToString('N'))
cargo run --release --locked --example personal_year -- "$demo"
```

The path must be absolute and must not already exist. The example creates synthetic notes and chat logs in that directory and prints the path to a 2026 review. Open the Markdown file and follow a project link to the source. No access to your real conversations is required. [Temporary directory examples for PowerShell and POSIX shells](README.en.md#run-a-private-demo)

## Connect an assistant

Register once in each client you use. Start with compact, read-only access.

| Client | First connection |
| --- | --- |
| Codex | `codex mcp add memoquay -- memoquay mcp --compact` |
| Claude Code | `claude mcp add --transport stdio --scope user memoquay -- memoquay mcp --compact` |
| Pi | `pi mcp add memoquay -- memoquay mcp --compact` |

[WorkBuddy](docs/clients/README.md#workbuddy) · [DeepSeek Harness](docs/clients/README.md#deepseek-harness) · [JSON configuration](docs/clients/mcp.json)

For a JSON editor, merge the entry below into your existing configuration. Skip this step if you already used the CLI. Set an absolute executable path if the client cannot find `memoquay`.

```json
{
  "mcpServers": {
    "memoquay": {
      "command": "memoquay",
      "args": ["mcp", "--compact"]
    }
  }
}
```

Point both clients at the same library. For the demo, set `MEMOQUAY_HOME` to the absolute directory path stored in `$demo` in each server environment and leave `MEMOQUAY_DIR` unset. Without overrides the default home is `~/.memoquay`.

> Search MemoQuay for “折扣” in the project “工厂报价助手”. Open the source, tell me who approves the final quote, and separate follow-up plans from observed results.

| Goal | How it works |
| --- | --- |
| Resume a task | In compact mode, call `memory_list` with `project` and `brief: true` for the latest note per category. For a topic, `memory_search` shows which words each note covers. Use `memory_read` to verify the relevant passages. |
| Save a decision | Add `--allow-save` for a trusted client to create and revise notes. Revisions guard against stale writes. Deletion and file imports stay disabled. |
| Recover prior conversations | Link a project locally, sync the authorized JSONL logs and grant `--history` to the client that needs them. |
| Review a year | Browse project, topic, monthly and annual Markdown pages. Recorded outcomes, plans, references and conversation leads stay separate. |

[Permissions and client configuration](README.en.md#connect-a-client) · [Codex configuration in Chinese](docs/guide.md#给助手的渐进式披露) · [Embedding example](examples/embedded.rs)

## What stays local?

Notes, attachments and the SQLite FTS5 index live on disk in plaintext. An assistant can send retrieved content to its model provider. Keep private profiles separate and authorize only the sources needed for each task.

Retrieval is lexical. A synonym may miss an entry. Generated headings and automatic categorization currently focus on Chinese. There is no built-in cross-device sync. [Storage and verification](docs/verification.md) · [Source and build notes](README.en.md#verify)
