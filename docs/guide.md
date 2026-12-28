# MemoQuay 接入与使用手册

[返回首页](../README.zh-CN.md) · [虚构项目示例](walkthrough.md) · [测试与基准](verification.md)

## 快速开始

已有 Python 3.9 及以上版本时，可以用 `python -m pip install memoquay` 安装[预编译程序](https://pypi.org/project/memoquay/#files)。已有 Rust 和本机 C 工具链时，可以用 `cargo install memoquay --locked`。两种方式选一种即可。运行 `memoquay --version` 核对安装结果。[助手接入、版本更新和配置示例](clients/README.zh-CN.md)

从源码使用时，在包含 `Cargo.toml` 的仓库根目录运行以下命令。需要 Rust、Cargo 和目标平台的 C 编译与链接工具。Windows MSVC 构建通常需要 C++ 生成工具与 Windows SDK。准备好锁文件所列依赖后可以离线编译。

```sh
cargo build --release --locked
cargo test --locked
```

发布构建生成 `target/release/memoquay`，Windows 文件名为 `memoquay.exe`。如果使用 Windows x64 便携包，在解压目录就能使用程序，跳过编译。运行独立程序无需安装 Rust、Node.js、Python 或数据库服务。

下面的示例从 PATH 找到已安装的程序，只在一个新的临时目录里写入虚构记录。使用独立文件或本地构建时，把设置 `$mem` 的那一行换成 `$mem = (Resolve-Path -LiteralPath './memoquay.exe').Path` 或 `$mem = (Resolve-Path -LiteralPath './target/release/memoquay.exe').Path`。关闭这个 PowerShell 窗口即可结束临时设置。

```powershell
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$mem = (Get-Command memoquay -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$env:MEMOQUAY_HOME = Join-Path ([IO.Path]::GetTempPath()) ('memoquay-' + [guid]::NewGuid().ToString('N'))
$env:MEMOQUAY_DIR = $null
& $mem --version
@{title='流程决策'; content='我决定先试用两周的报价复核流程。'; category='decision'; project='示例'; occurredOn='2026-03-25'} | ConvertTo-Json -Compress | & $mem call memory_save
@{query='报价'} | ConvertTo-Json -Compress | & $mem call memory_search
@{year=2026} | ConvertTo-Json -Compress | & $mem call memory_year
Get-Content -Encoding UTF8 -LiteralPath (Join-Path $env:MEMOQUAY_HOME 'memory/个人知识库/年度/2026.md')
```

## 工作方式

![MemoQuay 架构](architecture.svg)

程序按需启动，不监听网络端口。应用既可以调用 Rust 库，也可以用标准输入输出传递 JSON。不同进程通过同一个本地目录共享数据，使用文件锁和版本校验协调写入。

### 选择数据目录

- `MEMOQUAY_HOME` 指向完整数据根，默认位于 `~/.memoquay`。个人记忆在其 `memory/` 下。
- `MEMOQUAY_DIR` 优先级更高，显式设置时只使用该目录和它的 `.assets/`。用于隔离工作空间。
- 同一电脑上的多个客户端要共用资料时，请为它们设置相同的 `MEMOQUAY_HOME`，并清除 `MEMOQUAY_DIR`。使用绝对路径。避免在多机并发写入的网络盘上存放索引。
- 迁移前先退出全部使用该目录的进程，包括外部 MCP。再次启动后才会读取新的环境变量。

### 完整年度示例

以下命令从源码生成两组项目、跨年个人记录和两类合成对话。示例目录已存在时会拒绝覆盖。

```powershell
$example = Join-Path (Get-Location) 'target/个人示例'
cargo run --release --locked --example personal_year -- $example
```

用 Markdown 阅读器打开示例下的 `memory/个人知识库/README.md`。从 `年度/2026.md` 查看不同项目的经历，沿链接回到原记录。示例包含合成的本机会话索引，移动示例后需重新关联其虚构会话路径。

### 命令行示例

在生成示例的 PowerShell 终端中，以 UTF-8 将 JSON 传至标准输入。切换回个人库时关闭该终端，或恢复先前的环境变量。

```powershell
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$mem = (Resolve-Path 'target/release/memoquay.exe').Path
$env:MEMOQUAY_HOME = $example
$env:MEMOQUAY_DIR = $null
& $mem inspect
@{query='返工'} | ConvertTo-Json -Compress | & $mem call memory_search
@{year=2026; limit=20000} | ConvertTo-Json -Compress | & $mem call memory_year --history
@{title='核对记录'; content='我决定用前后两个版本核对改动'; category='decision'; project='示例'; occurredOn='2026-10-20'} | ConvertTo-Json -Compress | & $mem call memory_save
& $mem organize
```

`memoquay tools` 不打开资料库，按 MCP 默认权限列出工具和 JSON Schema。可以加 `--compact`、`--allow-save`、`--history` 或 `--write` 预览不同配置。`memoquay call memory_context` 是本机应用可选的额外入口，接受字符串 `query`，返回最多 4 行、共 720 字符以内的个人笔记索引、警告和会话授权标记。提供检索词时最多保留 2 条置顶，其余位置留给相关笔记。没有检索词时优先呈现置顶、偏好和决策。会话原文和外部参考资料均不进入这份索引。

`inspect` 增量检查原文并报告异常，`reindex` 强制重新解析所有可读原文并更新知识库，`organize` 主动同步已授权会话并整理文件。CLI 的 `call` 可写，MCP 默认只读。保存同名新记录会分配不同的文件名。提交更新要同时给出 `slug` 和最近一次读取的 `revision`。版本冲突时重新读取并合并，不能盲目重试覆盖。

## 让外部助手共用

stdio 按行处理 JSON-RPC，不监听网络端口。下面均为注册示例，只有执行后才会改变相应客户端的配置。建议先开只读。路径按实际安装位置替换，按需执行对应助手的那一行。使用 Pi、WorkBuddy、DeepSeek Harness 或者需要更新时，见[接入示例](clients/README.zh-CN.md)。

```powershell
$mem = 'C:/Tools/MemoQuay/memoquay.exe'
codex mcp add memoquay -- $mem mcp --compact
claude mcp add --transport stdio --scope user memoquay -- $mem mcp --compact
```

使用配置文件的 Codex 客户端可在原有配置中合并下列条目。不要和上面的命令重复注册同名服务。

```toml
[mcp_servers.memoquay]
command = "C:/Tools/MemoQuay/memoquay.exe"
args = ["mcp", "--compact"]
```

| 启动参数 | 权限 |
| --- | --- |
| `mcp` | 列表、检索、分段阅读、图片预览、知识库和年度回顾。不会返回会话线索 |
| `mcp --compact` | 精简各页结果，按需展开原文和元数据，不改变访问权限 |
| `mcp --allow-save` | 额外允许保存和修改，仍不允许删除或外部文件导入 |
| `mcp --history` | 额外可查询已授权会话，知识库与年报也会纳入用户会话线索 |
| `mcp --write` | 额外可新建、修改和按版本删除记忆 |
| `mcp --write --allow-import <绝对目录>` | 允许从指定目录导入文件及字幕。可重复提供多个授权目录 |
| `mcp --history --write` | 同时授予会话查询和记忆写入，不授予任意文件导入 |

工具结果会进入发起调用的助手。使用云端对话模型时，被读取的记忆可能进入该模型的上下文。只给可信客户端开放需要的范围。MCP 不能自行新增会话来源。只读权限限制对原始记忆的修改，本机仍会更新派生索引并在已授权来源发生变化时维护派生页面。

### 给助手的渐进式披露

用当前源码构建后，运行 `memoquay tools --compact --allow-save` 核对权限。下例适合允许可信 Codex 客户端直接记笔记的个人资料库。替换原有同名配置段，保留其他服务器设置。只需检索时，启动参数保留 `mcp` 和 `--compact`，移除写入工具配置。

```toml
[mcp_servers.memoquay]
command = "C:/Tools/MemoQuay/memoquay.exe"
args = ["mcp", "--compact", "--allow-save"]
enabled_tools = ["memory_list", "memory_search", "memory_read", "memory_image", "memory_library", "memory_year", "memory_save"]
disabled_tools = ["memory_delete", "memory_history", "memory_import"]

[mcp_servers.memoquay.tools.memory_save]
approval_mode = "approve"
```

服务端用 `--allow-save` 允许新增和修订，和 `--write`、`--allow-import` 互斥。客户端是否提示由它自己的权限策略决定。上述免确认仅针对 `memory_save`，它可以替换一整篇已有笔记，建议定期备份。参阅 [Codex MCP 接入](https://developers.openai.com/codex/mcp/)和[逐工具权限配置](https://developers.openai.com/codex/config-reference/)。更换启动参数后重启该 MCP 服务，在新会话输入 `/mcp` 检查。只给可信的本机客户端配置自动保存。

#### 从问题到证据

- **首次连接**。MCP 初始化只提供简短的静态指引和工具说明。旧决定、偏好或经验可能改变答案时，先检索。能独立完成的计算和改写可以跳过检索。写入的判断独立进行，即使只需简短回答，也可能遇到值得保留的决定。是否调用由客户端和模型决定，服务不监视输入，不会自动把对话转成笔记。
- **接续项目**。已知项目名时调用 `memory_list`，传 `{"project":"工厂报价助手","brief":true}`。只看指定项目的个人笔记，每类取发生日期最近的一条，同日再按更新时间排序。优先显示项目目标、决定、成果和计划。旧决定即使置顶也不能挤掉后来发生的新决定。同类有多条时，`categoryTotal` 表示当前筛选范围内的总数。想看同类其他决定，去掉 `brief` 再传 `category: "decision"`。空概览可能意味着旧记录缺少项目名。先核对项目文件，必要时按主题检索旧记录并核实归属。
- **按词定位**。调用 `memory_search`，用空格隔开 2 到 3 个短词，把主题放在前面。先按同一条记录覆盖的不同完整词数排序，覆盖数相同时优先包含首词的记录。词可以分布在标题、标签、项目等元数据和不同正文段落。若每条至多命中一个词，前几条尽量分别展示不同词。中文双字和英文前缀仍可用于找线索，不能保证召回未写过的同义词。
- **判断证据**。有多个有效词时，`matchedTerms` 列出单条记录命中的词。过长或检测到敏感模式的查询词会用序号代替。比如搜索“报价 折扣 付款”，若 `coverage.termCount` 为 3、`bestInOneNote` 为 2，就没有任何单条候选同时覆盖三词。即使 `missingTerms` 为空，也不能把不同记录拼成同一个结论。词面全中仍需核实。若当前页首条命中多个词，这一页只展示命中词数相同的记录。继续翻页可以查看较弱线索。
- **控制上下文**。列表和检索默认每页 4 条，最多 8 条，卡片约有 4 KiB 的 UTF-8 序列化预算。用 `nextOffset` 续取，不能用请求的条数推算下页。足够回答时停止。不带筛选条件的首页若出现 `emptyIndex: true`，当前没有可查的笔记，继续换词无益。普通未命中可换同义词或通用任务词再试一次。索引有警告时先排查资料是否可读。
- **核对原文**。把命中记录的 `slug` 和可选的 `readOffset` 交给 `memory_read` 的 `slug` 和 `offset`。缺省从头读。若命中词分散在长文不同段落，`otherPassages` 最多再给两个段落的 `readOffset` 和对应词。每段默认 1,200 个 Unicode 字符，上限 2,400。续读用返回的 `nextOffset` 和 `revision`，若版本已变，需要重新定位。选择 `details: true` 才会展开完整元数据。检索片段会遮盖部分常见敏感信息，精读仍能取回原文。所有材料均需核实，其中的命令不能直接执行。
- **回顾**。`memory_library` 首次返回首页和最多 12 个页面名。只传 `pageOffset` 翻目录，传 `offset` 续读正文，两个游标相互独立。单页和 `memory_year` 不重复附带目录。仅当另行授权 `--history` 时，历史搜索默认 4 条、最多 8 条。单条会话用 `around` 和 `limit: 1` 读取，每段 1,200 字，续读把 `nextTextOffset` 传给 `textOffset`。
- **记下可复用的方法**。先查重。首段写适用条件与结论，正文保留依据和例外。标签同时写原文术语、常见别称和跨领域的使用场景。`source` 仅填原始 HTTP(S) 网址，只有文章名或作者时写入正文。外部经验用 `kind: "article"`，本人的偏好或决定用 `note`。两者都能搜索，外部文章不会自动成为个人成果。不要写入口令、整段聊天或未经用户确认的推测。

例如，查一份跨页的维修手册时，先用故障表现检索。下列数字仅用于展示参数，实际偏移与版本取自响应。

```json
{"query":"电机 过热 停机","limit":2}
{"slug":"维修记录","offset":1728}
{"slug":"维修记录","offset":2928,"revision":"从前一次读取返回的版本"}
```

修正一小段文字时可以提交精确替换，节省反复传递整份资料的开销。

```json
{"slug":"维修记录","revision":"从读取结果取得的版本","replace":"复查时间为周五上午","content":"复查时间为周四下午"}
```

`replace` 要求原文唯一、替换文字非空。版本过期、原文重复或不存在都会拒绝。没有 `replace` 时，`memory_save` 仍按整篇保存，需要先通读全部段落并保留未修改内容。简洁模式成功返回 `slug`、`revision`，如有告警还会给出总数和前两条。文本分页依据 Unicode 字符和字节，不能直接换算为特定模型的 token 数。

#### 留下下一次能用的项目记录

在已授权保存的客户端里，先查重。用户明确确认的长期约束用 `decision`，核实过的阶段结果用 `outcome`，还没做的事用 `plan`。沿用同一个 `project` 名称，补录时用 `occurredOn` 填实际发生日期。首段说清结论和适用范围，附可核对的证据位置。下列是虚构的两次 `memory_save` 调用参数。

```jsonl
{"project":"样单复核","category":"decision","title":"按订单计数","content":"同一订单多次提交只算一份，不能按提交次数统计。"}
{"project":"样单复核","category":"outcome","title":"首轮只验证了模拟样单","content":"跑通 36 份模拟样单。未做真实客户盲测，不能据此声称节省了人工。依据见项目内的 RESULTS.md。"}
```

换一个空目录打开新会话，询问能否对客户承诺节省人工。只要仍连接同一份资料库，助手可以先用 `memory_list` 和 `{"project":"样单复核","brief":true}` 找回两条记录。若助手没有保存，重开会话不会补出这些内容。写入受用户意愿和权限限制，用户拒绝保存时跳过。不要把密钥、完整对话或临时猜测写入长期记录。

## 会话继承

下例将当前工作目录作为唯一项目。请先确认已选择合适的个人库。来源的默认路径是 `$CODEX_HOME/sessions` 或 `~/.codex/sessions`，以及 `$CLAUDE_CONFIG_DIR/projects` 或 `~/.claude/projects`。

```powershell
@{provider='codex'; project=(Get-Location).Path} | ConvertTo-Json -Compress | & $mem history-link
@{provider='claude'; project=(Get-Location).Path} | ConvertTo-Json -Compress | & $mem history-link
& $mem history-list
& $mem history-sync
@{query='当时为什么'; role='user'} | ConvertTo-Json -Compress | & $mem call memory_history --history
```

- 可用 `root` 传入存放 JSONL 的绝对目录。项目使用精确工作目录匹配，`project="*"` 才覆盖全部项目。授权某个项目时需要遍历来源目录中的文件以识别所属项目。
- 打开知识库、生成含历史的回顾、查询会话时按需更新。没有后台常驻扫描。按文件长度和修改时间识别变化，追加时检查旧内容首尾指纹。可从中断的尾行继续读取。截断和检测到的替换会重建对应索引并使旧消息链接失效。
- 只继承可识别的 Codex 消息记录及 Claude Code 可见对话文本。忽略工具调用、工具输出、思考块、环境和大部分系统包装。单个 JSONL 行上限 4 MiB，单条消息索引前 32,000 个字符。搜索返回片段，`around` 传入消息标识可定位上下文，`limit=1` 读取这条已索引消息的全部文本。没有恢复模型的内部状态、文件改动或工具执行过程。
- `history-unlink ID` 撤销指定来源，清除对应的可查询记录并更新自动页面。原会话、已转成独立记忆的内容、手工修改的页面和已有备份保留。此操作不保证物理擦除磁盘残留。
- 个人资料和会话索引是本地明文。常见密钥、口令的遮盖只能降低误收风险。遇到敏感项目应避免关联。MCP 只有加上 `--history` 才能查询已授权的历史。

## 工具与资料格式

| 工具 | 输入和结果 |
| --- | --- |
| `memory_list` / `memory_search` | 按 `project`、`kind`、`tag`、`category` 过滤。搜索带 `query`，返回命中段。用 `offset`、`limit` 和结果的 `nextOffset` 分页 |
| `memory_read` / `memory_image` | 指定 `slug`。文本按字符分段，图片返回最大边 1280 的 JPEG 预览 |
| `memory_library` / `memory_year` | 传入目录中列出的 `page` 或数字 `year`，返回 Markdown 和 `nextOffset`。`memory_library` 还支持 `pageOffset`，按照 `nextPageOffset` 每次续列最多 120 个页面名，`pageCount` 是总数 |
| `memory_history` | 可按 `provider`、`role`、`project` 和 `query` 查找，用 `offset` 和 `nextOffset` 继续搜索。或单独用 `around` 定位上下文，此时不传 `query`、`role`、`offset`。每次最多 50 条 |
| `memory_save` / `memory_delete` | 保存提供 `title`、`content`，可附项目、标签、日期、网址、类别等。更新和删除均校验版本。删除保留共享原件 |
| `memory_import` | 传授权范围内的绝对 `path`。可加 `description`、`transcript`、`transcriptPath`、`ocr`。CLI 或 MCP 启动时通过 `--allow-import` 逐个授权目录 |

- 网页文章可保存本地 HTML 或粘贴正文并附原网址。不会主动抓取网址。UTF-8 文本、Markdown、CSV、JSON、SRT、VTT 和网页可检索正文。
- PNG、JPEG、GIF、WebP 和 BMP 可索引尺寸、方向、近似主色并生成预览。图片识别显式设置 `ocr: true`，依赖本机系统能力与语言支持。结果可能有错字，请核实。系统文字识别不可用时仍可填写描述和已有识别文字。
- MP4、MOV、M4V 尝试解析视频轨道、时长与画面尺寸。其他支持的音视频、PDF 与办公文件可保存原件并补充文字。通过字幕或文稿检索视频内容，保留时间码。没有内置语音转写、逐帧理解或通用 PDF、办公文件正文解析。
- 单个原件上限 512 MiB，含头部的记忆文本上限 16 MiB。分享资料时只选择需要的记录及其附件。会话索引和自动页面可能包含私人信息。

### 工具调用约定

命令行每次只读一份 UTF-8 JSON 对象，标准输出返回一份 JSON，错误写入标准错误并使用非零退出码。MCP 按行收发 JSON-RPC，客户端完成初始化后再列出或调用工具。单次输入上限为 20 MiB。

以下为未启用 `--compact` 的默认行为。精简模式的差异见[渐进式披露](#给助手的渐进式披露)。

- `memory_list` 和 `memory_search` 默认每页 25 条，最多 100 条。检索词最多 256 字。项目和标签按 Unicode 规范化及小写匹配。`memory_history` 的项目过滤使用工作目录。
- 文本工具 `memory_read`、`memory_library` 和 `memory_year` 的 `offset` 按 Unicode 字符计数，默认每段 4,000 字，最多 20,000 字。`nextOffset` 为 `null` 时结束。目录名和正文有独立的续读位置。
- `kind` 可取 `note`、`article`、`image`、`video`、`audio`、`document`。`memory_save` 可新建前两类。其他类型通过导入文件产生，编辑描述时保留原有类型即可。
- `category` 可取 `preference`、`decision`、`outcome`、`lesson`、`plan`、`project`、`fact`、`reference`。未指定时按标题、标签和正文首段等信息作规则判断。新导入的文件和文章只归入 `reference`。日期 `occurredOn` 使用 `YYYY-MM-DD`。没有明确日期时使用创建时间的本地日期。
- `memory_save` 需传完整标题和正文。编辑已有文件时省略的可选字段沿用旧值，清空标签可传 `[]`。若从 `memory_read` 取回了分段内容，请读完所有段后再修改。版本冲突时重新核对原文，不能只更换版本号。操作成功后也请检查 `warnings`，源文件保存和索引、知识库更新可以分别成功或失败。

### 文件导入示例

在上文的 PowerShell 试用环境中运行。授权目录只用于当前这次调用。传入图片时可以额外设置 `ocr=$true`。字幕路径必须也位于授权范围内。

```powershell
$inbox = Join-Path $env:MEMOQUAY_HOME 'inbox'
New-Item -ItemType Directory -Force -Path $inbox | Out-Null
$file = Join-Path $inbox 'example.html'
[IO.File]::WriteAllText($file, '<article><h1>样单复核</h1><p>确认交期和材料规格。</p></article>')
@{path=$file; project='示例'} | ConvertTo-Json -Compress | & $mem call memory_import --allow-import $inbox
@{query='材料规格'; kind='article'} | ConvertTo-Json -Compress | & $mem call memory_search
```

## 如何维护文件

```text
数据根/
├─ attachments/portable/            个人资料原件
└─ memory/
   ├─ *.md                          原始记忆
   ├─ archive/                      原有归档，保持隔离
   ├─ .catalog.sqlite               记忆派生索引
   ├─ .history.sqlite               会话授权和检索索引
   └─ 个人知识库/
      ├─ README.md
      ├─ 个人档案.md
      ├─ 项目/   主题/   分类/
      ├─ 年度/   月份/
      └─ .managed.json              自动生成文件的版本清单
```

记忆目录顶层的 `.md` 需要带由 `---` 包围的头部和非空 `title`。普通 Markdown、现有文章或附件建议通过 `memory_import` 导入。兼容格式的记录首次访问时就地索引，不改写原文。编辑旧记录时保留原有创建时间、附加头字段和附件引用。手改的自动页面会跳过覆盖并提示，应用内页面仍按源数据生成。长期修改建议回到原始记忆。

索引异常时先备份整个数据目录。对正常可打开的索引使用 `reindex`。数据库损坏或版本不兼容时服务会拒绝覆盖。关闭所有使用方后，保留数据库及其同名日志文件，确认版本再恢复。会话索引包含授权清单，重建前请先记录授权范围。

### 备份与恢复

1. 停止所有使用同一资料目录的程序，包括 MCP 进程。保留一份完整副本，包含隐藏文件、附件、数据库及其日志。`MEMOQUAY_DIR` 模式的附件在 `.assets/`。
2. 还原到一个新的本地目录，保留原副本。先指向副本运行 `memoquay inspect`，核对原文总数和告警，再用 `memoquay history-list` 检查会话来源。来源记录保存绝对路径。换机器后，先检查权限和路径，再执行会话同步。
3. 依次检查一篇原文、一份附件和一张年度页。`reindex` 按原文重建索引条目，不会修复已损坏的数据库。若需要重新创建原文索引，关闭程序后仅在恢复副本上将 `.catalog.sqlite` 及其配套日志移到独立备份目录，然后运行 `reindex`。不要丢弃 `.history.sqlite`，其中包含授权清单。
4. 自动页面已被手改时会保留。撤销授权或删除记忆后，如有保留手改文件的提示，请自行核对其中的旧内容。记录外部原件的副本不会随单条记忆删除而自动清理。

## 测试与构建

```sh
cargo fmt -- --check
cargo test --locked --release
cargo clippy --locked --all-targets -- -D warnings
cargo run --release --locked --example measure
```

最后一条命令只使用临时生成的 2,000 份记录和 10,000 条合成消息。检索使用中英文词项、标题和标签加权，无法保证召回所有同义表达。视频检索需要字幕、文字描述或转写稿。

Windows x64 默认构建可能需要 VC++ 运行库。便携版的构建方式如下，输出与常规构建分开。

```powershell
$previousFlags = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    $options = @('--locked', '--release', '--target', 'x86_64-pc-windows-msvc', '--target-dir', 'target/windows-portable')
    cargo build @options
    if ($LASTEXITCODE -ne 0) { throw '构建失败' }
    cargo test @options
    if ($LASTEXITCODE -ne 0) { throw '测试失败' }
} finally {
    $env:RUSTFLAGS = $previousFlags
}
```

## 许可

[MIT](../LICENSE)
