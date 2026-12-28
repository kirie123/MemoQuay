# MemoQuay

A local Markdown memory library, command-line tool and MCP server. Ask a second assistant why a decision was made, then open the note it came from. Search uses SQLite FTS5. No embeddings or external service are required.

## Install

```sh
python -m pip install memoquay
memoquay --version
```

The wheel installs the native `memoquay` command. It has no Python import API or runtime Python dependencies. To upgrade in the same environment, run `python -m pip install --upgrade memoquay` and restart connected assistants.

## Connect a local assistant

Choose the command for the client you use. Register once per client.

```sh
codex mcp add memoquay -- memoquay mcp --compact
claude mcp add --transport stdio --scope user memoquay -- memoquay mcp --compact
pi mcp add memoquay -- memoquay mcp --compact
```

For other local stdio MCP clients such as WorkBuddy and DeepSeek Harness, set the command to `memoquay` and arguments to `["mcp", "--compact"]`. Use the full executable path if the client does not inherit your shell's PATH.

Note access starts read-only. Add `--allow-save` only for a trusted assistant that should create and revise notes. That option does not enable deletion, external file import or chat history. All clients that share a library should use the same absolute `MEMOQUAY_HOME`. The default is `~/.memoquay`. An explicit `MEMOQUAY_DIR` takes precedence.

Use a separate profile for a demo. Save a fictional decision with a trusted client, search from a second one and open the returned source. A local library stores plaintext files. Content an assistant retrieves can reach that assistant's model provider.

[Full guide](https://github.com/kirie123/MemoQuay/blob/main/README.en.md) · [中文指南](https://kirie123.github.io/MemoQuay/) · [Source](https://github.com/kirie123/MemoQuay)
