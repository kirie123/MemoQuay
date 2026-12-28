# 更新 MemoQuay 与接入其他助手

[English](README.md) · [首次安装](../../README.zh-CN.md#安装) · [目录与权限](../guide.md#让外部助手共用) · [验证记录](../verification.md)

## 已经装好了，怎样升级？

先备份资料目录，把副本放在公开仓库之外。关闭正在使用程序的助手，在原环境里选择与首次安装相同的方式更新。

| 安装来源 | 更新命令 |
| --- | --- |
| pip | `python -m pip install --upgrade memoquay` |
| Cargo | `cargo install memoquay --locked` |
| uv tool | `uv tool upgrade memoquay` |

安装时尽量选择能长期使用的路径。构建目录和一次性虚拟环境里的程序可能会被清理。用 `memoquay --version` 查看版本，重启 MCP 连接。可执行文件路径没变，就不用重新注册。升级无需新建资料库。若重启后找不到原来的笔记，先核对两个助手的系统账户和资料目录。

## 首次接入

[装好命令行程序](../../README.zh-CN.md#安装)后，选对应的一行。默认只读笔记，`--compact` 控制每次返回的内容长度。

| 助手 | 只在首次接入时执行 |
| --- | --- |
| Codex | `codex mcp add memoquay -- memoquay mcp --compact` |
| Claude Code | `claude mcp add --transport stdio --scope user memoquay -- memoquay mcp --compact` |
| Pi | `pi mcp add memoquay -- memoquay mcp --compact` |

可用 `codex mcp get memoquay --json` 核对命令与参数，用 `claude mcp get memoquay` 检查连接状态。[Pi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md) 可用 `pi mcp list` 确认连接。已有会话里执行 `/reload`。支持按需加载的 Pi 版本也可以在首次接入时执行 `pi mcp add --exposure deferred memoquay -- memoquay mcp --compact`。添加同名服务前先检查旧配置，以免覆盖自定义路径和权限。

## WorkBuddy

在[自定义连接器](https://cloud.tencent.com/document/product/409/134704)里选择「配置 MCP」。支持 JSON 输入时，使用 [mcp.json](mcp.json)。已有 `mcpServers` 时，只合并里面的 `memoquay` 条目，保留其他服务。制作[连接器包](https://open.workbuddy.cn/docs/connector)时，一个包只放一个服务。使用表单时分别填入下表的值。

| 字段 | 值 |
| --- | --- |
| 服务名 | `memoquay` |
| 传输 | `stdio` |
| 命令 | `memoquay` |
| 参数（逐项填写） | `["mcp", "--compact"]` |

这里使用已安装的本地程序，无需额外的转接工具或服务密钥。已验证这份 JSON 可以启动服务、枚举工具并执行查询，尚未在 WorkBuddy 桌面界面内完成验证。

## DeepSeek Harness

Web 或桌面版在 Settings 的 MCP 管理页添加本地服务，字段沿用上表。程序和资料目录都要位于运行 Harness 的机器上。如果自行维护 Cordis 组合，将 [cordis.yml](cordis.yml) 中的一条记录并入已有列表。同一服务只选一种方式，保留原有配置。该片段适用于基础组合，不能直接用作补丁文件。

默认公开 `mcp__memoquay__memory_search` 等工具。要节省上下文，可在支持[按需加载](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/mcp/mcp-client/README.zh.md)的版本中，把下列一行放在 `config` 内，与 `args` 对齐。

```yaml
toolLoading: on-demand
```

此时助手先看到工具摘要，可通过 `mcp__memoquay__load_tools` 传入 `{"tools":["memory_search"]}`，只加载这次查询所需的定义。按需加载不限制权限。已通过官方 MCP 客户端验证两种模式，未测试整个桌面应用。

## 接入后怎样检查

如果桌面应用找不到命令，在装好程序的终端运行 Windows PowerShell 的 `(Get-Command memoquay -CommandType Application | Select-Object -First 1).Source`，或 macOS / Linux 的 `command -v memoquay`。将返回的绝对路径填入 `command`，参数单独填写。若看到多个版本，核对助手实际使用的那个路径。

运行 `memoquay tools --compact` 可检查默认的六个工具。在助手里试一次只读查询。选择你愿意让该助手读取的资料，返回内容可能会进入云端模型。

> 用 memory_search 查找示例项目里有关报价复核的笔记。只返回标题和来源。如果没找到就停下，不要写入。

空结果也能证明服务可用。几位助手要共用笔记时，使用同一账户的默认目录 `~/.memoquay`，或指定同一个绝对路径 `MEMOQUAY_HOME`。若设置了优先级更高的 `MEMOQUAY_DIR`，先核对它是否指向预期的隔离目录。

只对可信客户端追加 `--allow-save`，允许它新建和修订。删除、外部文件导入和历史查询继续关闭。接入新助手不会自动导入它的聊天历史。已支持的会话来源和授权方式见[会话继承](../guide.md#会话继承)。
