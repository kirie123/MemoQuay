# MemoQuay · 大模型长期记忆与本地知识库

**换个助手，仍然能说清当初为什么这样做。**

[English](README.md) · **简体中文** · [项目主页](https://kirie123.github.io/MemoQuay/) · [看一次完整复盘](docs/walkthrough.md) · [接入与使用手册](docs/guide.md) · [MIT](LICENSE)

MemoQuay 是一套供人和 AI 助手共用的本地记忆库，提供 MCP 服务、CLI 和 Rust 库。让 Codex 和 Claude Code 连接同一份 Markdown 知识库，就能跨助手、跨会话检索笔记、资料和经你授权的项目对话。**保存、检索、整理和生成年度回顾都可离线运行，无需 LLM、Embedding 模型或 API 密钥。**

[![工厂报价助手的记忆检索示例，从折扣审批决定追溯到样单试用结果和下一步计划](docs/decision-trail.zh-CN.svg)](docs/walkthrough.md)

## 换一个 AI 助手，如何接着做？

> 当时为什么没让系统直接报价？试用有结果吗？客户付钱了吗？

在仓库自带的[虚构示例](examples/personal_year.rs)中，答案散落在几个月的记录里。打开年度页，就能沿着项目找到三条不同性质的证据。

| 发生时间 | 记录 | 能得出的结论 |
| --- | --- | --- |
| 2 月 12 日 · 决定 | 第一版只标出缺失字段 | 折扣需审批，最终报价由销售负责人确认 |
| 3 月 6 日 · 成果 | 20 份匿名样单里，有 4 份缺少交期 | 做过一次样单复核，尚无实际成交证据 |
| 5 月 13 日 · 计划 | 第二轮要核对返工和付费意愿 | 还需要后续记录才能判断客户是否愿意付费 |

这三条记录都能点回原文。年报还会并排列出“工厂报价助手”和“工艺短片”里与返工有关的两次复盘。即使没有助手在线，你也可以直接打开这些文件。

## 为什么选 MemoQuay

- **带着过去的工作换工具。** 按项目关联已有的本机会话日志，之后按需增量更新。查到一句话后，可以看前后文，区分当时是你做了决定，还是助手提了建议。撤销来源会清除对应索引并更新自动页面。
- **把线索、资料和个人成果分开。** 会话只贡献活动概览和待核实的发言。文章、图片和视频归为参考资料。年度页只统计个人笔记中归为成果的条目。分类可修正，实际完成情况仍需核实。
- **不用先规划整套目录。** 保存笔记时写清项目和发生日期，就能得到项目、主题、分类、月份和年度视图。自动生成的页面带原文链接，手改过的页面会保留并提示。
- **中文资料和原件一起找。** 可搜索本地网页正文、图片 OCR 文本和带时间码的字幕。中文双字索引、短词回退和英文前缀检索均在本机完成。重复原件按内容和扩展名复用。
- **换个助手接着做。** 在 `mcp --compact` 下，`memory_list` 传 `project` 和 `brief: true` 可查看项目各类最新笔记，先看目标、决定、成果和计划。空结果会提醒核对项目文件。
- **需要多少就读多少。** 多词搜索会标出每条笔记命中的词，相关证据散落在同一篇长文时可直接跳读相应段落。服务会提示助手检索，并在已授权时提醒保存明确的长期决定和已核实的进展。启动时不会附上私人笔记，是否调用由客户端与模型决定。
- **让多个工具共用同一份资料。** Rust 库、JSON 命令行和 stdio MCP 使用同一套读写逻辑。进程间文件锁和 `revision` 校验防止两个助手静默覆盖同一条记录。MCP 默认只读，查询会话、改写和文件导入分别授权。

## 如何让 Codex 和 Claude Code 共享记忆？

让两个 MCP 客户端使用同一份本地库。下面这段话可以在运行过虚构示例、且客户端已指向演示目录后使用。

> 从 MemoQuay 的“工厂报价助手”项目检索“折扣”，读出原文。谁负责最终报价？样单试用证明了什么？哪些事情还只是计划？

检索时先看 `memory_search` 的命中片段，再通过 `memory_read` 核对相关原文。已有笔记可直接查询。要查历史会话，需要在本机单独授权来源并同步。具体步骤见[接入配置](#让助手接入)和[会话继承](docs/guide.md#会话继承)。

### 适用范围与限制

MemoQuay 主要依赖词项、标签和规则。比如只写了“交期遗漏”，用“延期风险”搜索可能找不到。它不提供通用关系图谱、托管式多租户服务或跨设备同步。生成的是带出处的结构化回顾，叙述性总结可交给你选择的助手。数据以明文保存在本机。

在 Windows x64 上用 2,000 份合成笔记做过一次本机测试。检索低频词“深海勘测”的中位耗时为 5.6 毫秒，高频词“客户”为 30.8 毫秒。[测试条件和完整结果](docs/verification.md)可供复现，这些数据不代表其他机器或资料规模下的表现。

## 安装

按当前环境选一种方式，安装后用 `memoquay --version` 核对版本。

| 来源 | 首次安装 | 在原环境更新 |
| --- | --- | --- |
| [PyPI](https://pypi.org/project/memoquay/) | `python -m pip install memoquay` | `python -m pip install --upgrade memoquay` |
| [crates.io](https://crates.io/crates/memoquay) | `cargo install memoquay --locked` | 重跑安装命令 |

pip 安装需要 Python 3.9 及以上版本。[预编译包](https://pypi.org/project/memoquay/#files)包含原生命令行程序和 MCP 服务，面向 Windows x64、Intel 和 Apple 芯片的 Mac，以及 glibc 2.28 及以上的 Linux x64 和 ARM64。无需编译 Rust，包内不含 Python 导入接口。Cargo 安装需要 Rust 和 C 工具链。

更新前先关闭使用它的助手，完成后重新打开。程序路径没变，就无需重新注册服务。[更新说明和客户端配置](docs/clients/README.zh-CN.md) · [直接接入助手](#让助手接入)

## 先用虚构资料试一次

需要 Rust、Cargo 和目标平台的 C 编译与链接工具。Windows MSVC 构建需要相应的 C++ 生成工具与 Windows SDK。首次构建需要获取 `Cargo.lock` 中的依赖。

```sh
git clone https://github.com/kirie123/MemoQuay.git
cd MemoQuay
cargo build --release --locked
```

以下示例只向新建的临时目录写入虚构记录，不读取你的个人会话。它会生成可点击的项目页、月度页和年度回顾。命令最后打印年报路径。

**Windows PowerShell**

```powershell
$demo = Join-Path ([IO.Path]::GetTempPath()) ('memoquay-' + [guid]::NewGuid().ToString('N'))
cargo run --release --locked --example personal_year -- "$demo"
Get-Content -Encoding UTF8 -LiteralPath (Join-Path $demo 'memory/个人知识库/年度/2026.md')
```

**macOS 和 Linux**

```sh
demo="$(mktemp -d)/demo"
cargo run --release --locked --example personal_year -- "$demo"
cat "$demo/memory/个人知识库/年度/2026.md"
```

[跟着示例检索原文、查看会话、核对统计](docs/walkthrough.md) · [直接保存第一条笔记](docs/guide.md#快速开始)

## 让助手接入

![桌面应用、脚本与 MCP 客户端共享 MemoQuay 本地记忆服务](docs/architecture.svg)

选你使用的助手，首次接入执行一次。以下命令仅开放笔记的读取权限。

| 助手 | 首次接入 |
| --- | --- |
| Codex | `codex mcp add memoquay -- memoquay mcp --compact` |
| Claude Code | `claude mcp add --transport stdio --scope user memoquay -- memoquay mcp --compact` |
| Pi | `pi mcp add memoquay -- memoquay mcp --compact` |

[WorkBuddy](docs/clients/README.zh-CN.md#workbuddy) · [DeepSeek Harness](docs/clients/README.zh-CN.md#deepseek-harness) · [JSON 配置](docs/clients/mcp.json)

使用 JSON 配置的客户端，可以把下面的服务条目合并到现有配置中。已经通过命令行接入的助手无需再配置。找不到程序时，把 `command` 改为可执行文件的绝对路径。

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

默认只开放 6 个工具。`memory_list`、`memory_search` 和 `memory_read` 用来浏览、检索和读原文。`memory_image`、`memory_library` 和 `memory_year` 提供图片预览、知识库与年度页。运行 `memoquay tools` 可以离线查看当前权限下的工具及参数。

| 你需要的能力 | 额外配置 |
| --- | --- |
| 让两个助手使用同一份资料 | 使用相同的 `MEMOQUAY_HOME`。默认 `~/.memoquay`。`MEMOQUAY_DIR` 会优先选择隔离目录 |
| 查询既有会话 | 先用 `history-link` 授权指定项目，再以 `mcp --history` 启动 |
| 按需读取，允许保存与修订 | `mcp --compact --allow-save`。不开放删除、导入或历史，见[渐进式披露与 Codex 配置](docs/guide.md#给助手的渐进式披露) |
| 保存或删除笔记 | `mcp --write`。更新和删除须提交当前版本 |
| 导入本地文件 | `mcp --write --allow-import <绝对目录>`。可以指定多个目录 |

例如，用户问“这个故障以前怎么处理过”，先用故障表现查 `memory_search`。精简模式默认首批最多 4 条。若需核对证据，传 `slug` 和命中的 `readOffset` 给 `memory_read` 的 `slug` 和 `offset`。修订时可用当前版本和唯一原文替换一小段。运行 `memoquay tools --compact --allow-save` 可检查当前构建是否支持。

**隐私边界**

不用后台服务，也不监听网络端口。只读客户端仍可读取你已有的个人记录，宿主助手可能将结果发给它使用的模型。请按需开放权限，勿将真实记忆目录提交到 Git。撤销会话授权不会删除原日志、已独立保存的笔记、手改页面或备份。

## 开发与验证

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
cargo run --release --locked --example measure
```

[测试与基准](docs/verification.md) · [工具参数、媒体边界、备份与恢复](docs/guide.md) · [Rust 接入示例](examples/embedded.rs) · [MIT 许可](LICENSE)
