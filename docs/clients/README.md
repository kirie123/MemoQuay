# Update MemoQuay or connect another agent

[简体中文](README.zh-CN.md) · [First install](../../README.md#install) · [Permissions](../../README.en.md#connect-a-client)

## Update an existing installation

Stop clients using the executable, especially on Windows. Use the same installer and environment as before. Back up your private library before changing versions. Keep the backup outside the public repository.

| Installed with | Update |
| --- | --- |
| pip | `python -m pip install --upgrade memoquay` |
| Cargo | `cargo install memoquay --locked` |
| uv tool | `uv tool upgrade memoquay` |

Use a permanent installation path. Build output and temporary environments may disappear. Check `memoquay --version`, then restart the MCP connection. If the path is unchanged, the existing registration works. Updating the program does not require a new library. If all your notes appear to be missing, first compare the account and the library path used by each client.

## First connection

Install the CLI once. Choose the row for your client. These examples use stdio with compact output and read-only access to notes.

| Client | Run once |
| --- | --- |
| Codex | `codex mcp add memoquay -- memoquay mcp --compact` |
| Claude Code | `claude mcp add --transport stdio --scope user memoquay -- memoquay mcp --compact` |
| Pi | `pi mcp add memoquay -- memoquay mcp --compact` |

Inspect the configured command with `codex mcp get memoquay --json`, or check the connection with `claude mcp get memoquay`.

Run `pi mcp list` to check the [Pi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md) connection and `/reload` in an existing session. For deferred tools on supported Pi versions, use `pi mcp add --exposure deferred memoquay -- memoquay mcp --compact` when first registering. Inspect an existing server before reusing its name. A new entry can replace custom paths and permissions.

## WorkBuddy

Open [custom connectors](https://cloud.tencent.com/document/product/409/134704) and configure MCP. For a JSON editor, use [mcp.json](mcp.json). Merge only the `memoquay` entry into an existing `mcpServers` map. A [connector package](https://open.workbuddy.cn/docs/connector) takes a single server. For a form, enter the fields separately.

| Field | Value |
| --- | --- |
| Server name | `memoquay` |
| Transport | `stdio` |
| Command | `memoquay` |
| Arguments, one per field | `["mcp", "--compact"]` |

The server runs locally without a separate bridge or service key. The JSON launch command passed tool discovery and a query. The WorkBuddy desktop UI remains untested.

## DeepSeek Harness

In Web or Desktop, add a local server in MCP settings using the same fields. The executable and library must be on the machine running Harness. For a custom Cordis composition, merge the single row in [cordis.yml](cordis.yml) into the base list. Keep other rows intact. Use this entry in the base composition only. Avoid registering the same server through both methods.

The default mode exposes tools such as `mcp__memoquay__memory_search`. To load definitions [on demand](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/mcp/mcp-client/README.md) on supported versions, add this line under `config`, next to `args`.

```yaml
toolLoading: on-demand
```

The agent sees brief descriptions. It can call `mcp__memoquay__load_tools` with `{"tools":["memory_search"]}` to load just the query tool. This saves context and does not change permissions. Both modes were tested with the official MCP client. The full desktop application was outside that check.

## Check the connection

If your desktop app cannot find the program, run `(Get-Command memoquay -CommandType Application | Select-Object -First 1).Source` in PowerShell or `command -v memoquay` on macOS or Linux in the environment where you installed it. Use the absolute executable path as `command`. Leave the arguments separate. If more than one copy is installed, check the one your host uses.

Run `memoquay tools --compact` to list the six default tools. Test on notes you are comfortable sharing with the client. Retrieved content may reach its model provider.

> Use memory_search to find quote review notes in the demo project. Show only titles and sources. If none match, stop without writing anything.

An empty result can be a successful query. To share notes, use the same account's default `~/.memoquay` or set the same absolute `MEMOQUAY_HOME` for each client. Check for an overriding `MEMOQUAY_DIR` if results differ.

Append `--allow-save` only for a client you trust to create and revise notes. Deletion, file import and chat history stay disabled. Connecting an agent does not import its chat logs. See [history permissions](../../README.en.md#connect-a-client).
