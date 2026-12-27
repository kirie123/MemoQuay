# MemoQuay

**换个助手，仍然能说清当初为什么这样做。**

[English](README.en.md) · [看一次完整复盘](docs/walkthrough.md) · [接入与使用手册](docs/guide.md) · [MIT](LICENSE)

MemoQuay 是个人和 AI 助手共用的本地记忆库。它把你主动保存的笔记、导入的资料，以及经你授权的 Codex 和 Claude Code 会话，整理成一套可翻阅、可检索、能回到原文的 Markdown 知识库。**保存、检索、整理和生成年度回顾都可离线运行，无需 LLM、Embedding 模型或 API 密钥。**

## 六个月后，换一个助手继续工作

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
- **中文资料和原件一起找。** 可搜索本地公众号网页正文、图片 OCR 文本和带时间码的字幕。中文双字索引、短词回退和英文前缀检索均在本机完成。重复原件按内容和扩展名复用。
- **需要多少就读多少。** 用 `mcp --compact` 接入，助手先看少量命中片段，必要时直接跳到长文里的相关段落。遇到个性化建议或延续项目，服务会提示助手主动检索。启动时不会附上私人笔记，是否调用由客户端与模型决定。
- **让多个工具共用同一份资料。** Rust 库、JSON 命令行和 stdio MCP 使用同一套读写逻辑。进程间文件锁和 `revision` 校验防止两个助手静默覆盖同一条记录。MCP 默认只读，查询会话、改写和文件导入分别授权。

## 和其他记忆产品怎么选

本地 Markdown、MCP、跨会话记忆都有其他实现。MemoQuay 的侧重点是**从已有会话和原始资料出发，按项目和时间整理出人能直接核对的经历**。下面比较的是各项目公开文档中的典型工作流，功能可以重叠。

| 产品 | 从哪里开始 | 最适合解决的问题 |
| --- | --- | --- |
| **MemoQuay** | 显式保存的记录、本地文件、按项目授权的历史会话 | 个人想跨助手接续工作，追溯决定、区分计划与成果，并离线浏览项目与年度回顾 |
| [Basic Memory](https://docs.basicmemory.com/reference/technical-information) | 用 Markdown 记录实体、观察和关系，索引形成语义图谱 | 你想维护相互链接的知识笔记，让助手沿关系扩展上下文 |
| [Mem0 OSS](https://docs.mem0.ai/open-source/overview) | 应用提交消息，典型流程用模型提取事实，结合向量检索。也[支持直接保存原文](https://docs.mem0.ai/core-concepts/how-it-works) | 你在开发面向多个用户的应用，希望按用户、Agent 或会话召回个性化上下文 |

**选择前需要知道的取舍**

MemoQuay 主要依赖词项、标签和规则。比如只写了“交期遗漏”，用“延期风险”搜索可能找不到。它不提供通用关系图谱、托管式多租户服务或跨设备同步。生成的是带出处的结构化回顾，叙述性总结可交给你选择的助手。数据以明文保存在本机。

在一次 Windows x64 本机实测中，静态运行库版程序约 7.46 MiB。在 2,000 份合成笔记中检索低频词“深海勘测”的中位耗时为 5.6 毫秒，高频词“客户”为 30.8 毫秒。[测试条件和完整结果](docs/verification.md)可供复现，这些数据不代表其他机器或资料规模下的表现。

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

将 `target/release/memoquay`（Windows 为 `memoquay.exe`）放在固定位置，或使用 `cargo install --path . --locked`。在支持 stdio 的客户端中添加命令 `memoquay` 和参数 `mcp`。以下配置假设客户端能在 PATH 中找到程序，也可以将 `command` 改为可执行文件的绝对路径。

```json
{
  "mcpServers": {
    "memoquay": {
      "command": "memoquay",
      "args": ["mcp"]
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
