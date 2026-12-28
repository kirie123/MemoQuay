# MemoQuay setup and reference

**Switch assistants without losing the reason behind a decision.**

[Overview](README.md) · [简体中文](README.zh-CN.md) · [Walkthrough in Chinese](docs/walkthrough.md) · [Build and test notes](docs/verification.md) · [MIT](LICENSE)

MemoQuay is a local memory library for people and AI agents. It organizes notes, documents, media and authorized local conversations into a browsable Markdown library. Search, indexing, project pages and year-in-review reports work offline without an LLM, embeddings or API keys.

## What you get

Suppose a new assistant needs to explain why a quoting tool flags missing fields but leaves the final price to a person. In the [fictional sample](examples/personal_year.rs), three dated records answer different parts of the question.

| When | Evidence | What it supports |
| --- | --- | --- |
| February | Discounts required approval | The team chose to keep a human in charge of the final quote |
| March | Four of 20 sample quotes lacked delivery dates | A pilot found missing fields |
| May | Someone planned to interview customers | Willingness to pay remains unverified |

MemoQuay groups these entries by project and date and links them back to their source notes. It can also surface related lessons from different projects. An article, an assistant's suggestion or a question in an old chat does not count as a personal achievement. Categories on notes can be corrected. A recorded result remains a claim to check.

- **Resume work across tools.** Link existing Codex and Claude Code JSONL logs for one project, sync new lines on demand and retrieve a message in context. Revoke a source without changing the original logs.
- **Keep the files.** Open the generated project, topic, month and annual pages in a Markdown reader. Editable source notes and original files stay on your machine. Regeneration preserves manually changed pages and reports conflicts.
- **Search text and media.** Index saved HTML articles, image descriptions, optional system OCR and timestamped subtitles. Search uses Chinese character pairs, short-term fallback and word prefixes in SQLite FTS5.
- **Share one local store.** Embed the Rust library, run the JSON CLI or use MCP over stdio. File locks and revisions coordinate local writers. MCP starts read-only. History, writes and file imports require explicit access.

## Search limits

Retrieval uses words, prefixes and Chinese character pairs. Different wording can miss a match. The tool descriptions, automatic categories and generated headings currently target Chinese readers. Text can be stored in other languages. There is no hosted multi-tenant service, cross-device synchronization or built-in speech transcription. Use your own assistant if you want a narrative report.

## Install

Choose one way to install the native CLI and MCP server.

| Source | Install | Update in the same environment |
| --- | --- | --- |
| [PyPI](https://pypi.org/project/memoquay/) | `python -m pip install memoquay` | `python -m pip install --upgrade memoquay` |
| [crates.io](https://crates.io/crates/memoquay) | `cargo install memoquay --locked` | Repeat the install command |

The [wheels](https://pypi.org/project/memoquay/#files) require Python 3.9+ to install. They contain a compiled executable for Windows x64, Intel or Apple silicon Macs, and Linux x64 or ARM64 with glibc 2.28+. There is no Python import API. Cargo builds from source and requires Rust and a C toolchain.

Run `memoquay --version`. After an update, restart the assistant. If the executable path is unchanged, keep your existing MCP registration. [Update instructions and client configurations](docs/clients/README.md)

## Run a private demo

Build with a recent stable Rust toolchain and a C compiler and linker for bundled SQLite. On Windows with MSVC, use the C++ build tools and Windows SDK. The first build needs access to the dependencies pinned in `Cargo.lock`.

```sh
git clone https://github.com/kirie123/MemoQuay.git
cd MemoQuay
cargo build --release --locked
```

The demo creates a new directory with synthetic records only. It refuses to overwrite an existing directory. The last line of output is a path to the annual report.

**macOS or Linux**

```sh
demo="$(mktemp -d)/demo"
cargo run --release --locked --example personal_year -- "$demo"
(
  unset MEMOQUAY_DIR
  export MEMOQUAY_HOME="$demo"
  printf '%s\n' '{"year":2026}' | ./target/release/memoquay call memory_year --history
)
```

**Windows PowerShell**

```powershell
$demo = Join-Path ([IO.Path]::GetTempPath()) ('memoquay-' + [guid]::NewGuid().ToString('N'))
cargo run --release --locked --example personal_year -- "$demo"
Get-Content -Encoding UTF8 -LiteralPath (Join-Path $demo 'memory/个人知识库/年度/2026.md')
```

For an independent Rust integration run `cargo run --locked --example embedded`. The [example](examples/embedded.rs) writes and reads a note using two handles to the same temporary store.

## Connect a client

```mermaid
flowchart TB
    A[Desktop app] -->|Rust library| M[MemoQuay]
    B[Scripts and agents] -->|JSON CLI| M
    C[MCP clients] -->|stdio| M
    M --> D[Markdown notes and original files]
    M --> E[(SQLite FTS5)]
    M --> F[Project pages and annual reviews]
```

Use the [setup instructions for Codex, Claude Code, Pi, WorkBuddy and DeepSeek Harness](docs/clients/README.md). For another stdio client, use the configuration below. Put the executable on its PATH or set an absolute path for `command`.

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

Run `memoquay tools` to inspect the six default tools and their JSON schemas. Add the flags below to both `tools` and `mcp` to inspect and enable the corresponding operations.

Use `memoquay mcp --compact` for progressive disclosure. The initial guidance contains no private notes. For trusted clients with `--allow-save`, it also suggests recording durable user decisions and verified milestones. A model may still skip a call. No prompt watcher or embedding service is required.

- To resume a project, call `memory_list` with `{"project":"quoting","brief":true}`. It returns the most recent personal note per category by event date, then update time. Goals, decisions, outcomes and plans come first. Where `categoryTotal` exceeds one, remove `brief` and filter by category for other entries. An empty brief can mean the notes lack a project label.
- For a topic, use two or three space-separated terms, main topic first. `memory_search` favors notes covering more distinct terms, even across passages. Compare `coverage.bestInOneNote` with `coverage.termCount`. The `matchedTerms` of different notes may refer to unrelated events. Matches include metadata. Verify the underlying claim.
- Pages default to four items. A page can end before weaker matches or at the byte budget. An unfiltered first page with `emptyIndex: true` means there are no indexed notes to search. Pass the returned `nextOffset` as `offset`. Use `memory_read` with the note's `slug` and the optional `readOffset` as `offset`. Check up to two additional offsets in `otherPassages` when needed. Use the returned `revision` for subsequent reads.

| Flag | Capability |
| --- | --- |
| No flags | `memory_list`, `memory_search`, `memory_read`, `memory_image`, `memory_library`, `memory_year` |
| `--compact` | Short previews, passage offsets, bounded text and optional exact edits. Does not grant write access |
| `--allow-save` | Create or revise notes without granting deletion or file import. Incompatible with `--write` or `--allow-import` |
| `--history` | Query previously authorized logs with `memory_history` and include conversation clues in reports |
| `--write` | Create, revise and delete notes. Updates and deletions require the current revision |
| `--write --allow-import <absolute-directory>` | Import local files and transcripts from an approved directory. Repeat `--allow-import` for another directory |

With `--compact --allow-save`, `memory_save` accepts `slug`, `revision`, `replace` and `content` for a precise edit. The original text must match exactly once. Without `replace`, it expects a complete title and body. Read the whole entry before a full rewrite. See the [Codex example and cursor guide](docs/guide.md#给助手的渐进式披露). Client approval policy is separate from server permissions.

A local process can authorize session sources using `history-link` with JSON fields `provider` (`codex` or `claude`), `project` (absolute working directory) and optionally `root` (absolute log directory). Review sources with `history-list` and remove one with `history-unlink ID`. The MCP server cannot grant itself a new source. The local `call` command can write records.

**Privacy.** `MEMOQUAY_HOME` defaults to `~/.memoquay`. `MEMOQUAY_DIR` takes precedence and selects a standalone directory. Use the same profile for clients you want to share data with. Files and indexes are plaintext. The server has no network listener. The client can send retrieved data to its model provider. Read-only access restricts source edits but may refresh indexes and generated pages. Unlinking leaves original chats, independently saved notes, backups and hand-edited pages intact.

## Verify

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
cargo run --release --locked --example measure
```

The [benchmark](examples/measure.rs) uses 2,000 synthetic notes and 10,000 synthetic messages in a temporary directory. [MIT License](LICENSE).
