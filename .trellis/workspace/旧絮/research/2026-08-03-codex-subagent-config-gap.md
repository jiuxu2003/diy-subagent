# Codex 官方 subagent 配置项 vs 本项目支持面 — 差距分析

- 日期：2026-08-03
- 官方文档快照：`docs/official/003-codex-cli-docs.md`（下文引用格式 `docs L<行号>`，行号取自该文件）
- 判定标准：一个配置项只有走通完整链路 **Rust domain 模型 → codex 适配器 parse/render → DTO → zod contract → 前端编辑器 UI** 才算 ✅ 完整；任何一层缺失即 🟡 部分或 ❌ 不支持。

## 1. 结论速览

| 配置项 | 官方文档出处 | 支持状态 | 证据 |
| --- | --- | --- | --- |
| `name`（必填） | "Custom agent file schema"，docs L249-251、L282 | ✅ 完整 | 解析 `src-tauri/src/adapters/agents/codex.rs:54`；渲染 codex.rs:119；校验 `src-tauri/src/domain/agents/validation.rs:9-36`；contract `src/contracts/index.ts:64`；UI `src/features/agents/components/StructuredEditor.tsx:208-224` |
| `description`（必填） | 同上，docs L252、L283 | ✅ 完整 | codex.rs:55、codex.rs:120；validation.rs:45-51；contracts:65；StructuredEditor.tsx:225-240 |
| `developer_instructions`（必填） | 同上，docs L253、L284 | ✅ 完整 | codex.rs:56、codex.rs:121；validation.rs:52-58；contracts:66；StructuredEditor.tsx:241-263 |
| `model` | "Choosing models and reasoning" docs L111-112；schema 表 docs L255、L287 | ✅ 完整 | codex.rs:61、codex.rs:127；`src-tauri/src/domain/agents/model.rs:77`；contracts:20；UI 模型 Combobox + 目录拉取 StructuredEditor.tsx:611-655、`src-tauri/src/domain/ports/model_list_fetcher.rs:6-10`、`src-tauri/src/dto/mod.rs:155-173` |
| `model_reasoning_effort` | "Reasoning effort" docs L128-140；docs L255、L287 | 🟡 部分 | 后端全链路 codex.rs:62、codex.rs:129-132、model.rs:78、contracts:21；UI Select 档位表缺 `none`（StructuredEditor.tsx:69-86），详见 2.1 |
| `sandbox_mode` | "Approvals and sandbox controls" docs L230；示例 docs L351、L473 | ✅ 完整 | codex.rs:63、codex.rs:133-137；model.rs:79；contracts:22；UI 三档 Select StructuredEditor.tsx:131-136、676-697 |
| `nickname_candidates` | "Display nicknames" docs L255、L285、L293-320 | 🟡 部分 | 后端全链路 codex.rs:64、codex.rs:138-146、model.rs:80、validation.rs:111-115、contracts:23；**无任何编辑器 UI**，且未校验文档字符集规则，详见 2.2 |
| `mcp_servers`（每 agent） | docs L256、L287；示例 docs L388-390、L480-483 | 🟡 部分 | 仅通过 `extra_toml` 透传（codex.rs:147、codex.rs:170-182）与 original_bytes 原样保留（codex.rs:100-117、`src-tauri/src/services/agents.rs:525,560`）；无结构化模型、无 UI，详见 2.3 |
| `skills.config`（每 agent） | docs L256、L287；示例 docs L497-500 | 🟡 部分 | 与 `mcp_servers` 同机制；模板写入示例 `src-tauri/resources/templates/ui_fixer.json:25`；详见 2.3 |
| 其他任意 `config.toml` 键（agent 文件是"配置层"） | docs L244-247、L287 | 🟡 部分 | 同 `extra_toml`/保留机制（codex.rs:72-77 仅把未知键名放进 `preserved_fields`）；前端从不展示 `preservedFields`（仅 contracts:256 定义），详见 2.3 |
| 个人作用域目录 `~/.codex/agents/` | "Custom agents" docs L240-242 | ✅ 完整 | 默认根 `src-tauri/src/domain/agents/model.rs:24-30`、解析 `src-tauri/src/infrastructure/paths.rs:38-53`；扫描 agents.rs:135-146 |
| 项目作用域目录 `.codex/agents/` | docs L240-242 | ❌ 不支持 | 每平台只解析一个根目录（paths.rs:38-53）；用户覆盖是"替换"而非"叠加"（paths.rs:55-70）；contract 无 scope 概念（contracts:133-149），详见 2.4 |
| 内置 agent 重名遮蔽（`default`/`worker`/`explorer`，自定义优先） | docs L234-238、L276 | ❌ 不支持 | 校验层无内置名单/提示（validation.rs:9-36 只有字符规则），详见 2.5 |
| 一文件一 agent；省略可选字段则继承父会话 | docs L244、L255-257 | ✅ 完整 | render 单文件 codex.rs:158-163；"继承"哨兵→字段整体移除 codex.rs:215-224、StructuredEditor.tsx:42-47、767-774 |
| 文件名与 `name` 的关系（`name` 是 source of truth，文件名仅约定） | docs L289-291 | ✅（带行为差异，见 4.2） | 解析/清点以 `name` 字段为准 codex.rs:54、agents.rs:178-180；新装文件名强制 `{logical_name}.toml` agents.rs:513-518、codex.rs:159 |

## 2. 逐项分析（仅 ❌ / 🟡）

### 2.1 `model_reasoning_effort` — UI 档位表缺 `none`（🟡）

文档原文（docs L137-138）：

> **`minimal`** and **`none`**: Use when the selected model supports these lower-latency levels and the task needs little or no reasoning.

- 断链位置：仅前端 UI。后端不枚举取值（`CodexOverride.model_reasoning_effort` 是 `Option<String>`，model.rs:78；validation.rs 对其无校验），任意字符串可全链路通过。但 UI 是封闭 Select（StructuredEditor.tsx:661-674），选项来自每模型档位表 `codexEffortLaddersByModelPrefix`（StructuredEditor.tsx:69-77）与兜底表 `codexBaselineEffortLadder`（StructuredEditor.tsx:80-86），两者都不含 `none`，用户无法从零选出 `none`（已存值不在表内时才会保留为额外选项，StructuredEditor.tsx:120-127）。
- 实现面：只改 `src/features/agents/components/StructuredEditor.tsx` 的档位表（以及其注释中引用的档位来源说明）。无需动 Rust/DTO/contract。

### 2.2 `nickname_candidates` — 后端全通、前端无 UI；字符集规则未校验（🟡）

文档原文（docs L295-298、L303-304）：

> Use `nickname_candidates` when you want Codex to assign more readable display names to spawned agents. …
> Nickname candidates must be a non-empty list of unique names. Each nickname can use ASCII letters, digits, spaces, hyphens, and underscores.

- 已通的层：domain（model.rs:80）、校验"非空且不重复"（validation.rs:111-115 调 `validate_unique_non_empty`，validation.rs:171-191）、适配器 parse（codex.rs:64）/render（codex.rs:138-146）、serde DTO（`AgentDraft` 直接跨 IPC，dto/mod.rs:51、dto/mod.rs:82）、zod（contracts:23）。导入→编辑→写回全程不丢值。
- 断链位置：
  1. **前端编辑器无输入控件**：Codex 高级区只有 模型/思考强度/沙盒模式 三个字段（StructuredEditor.tsx:610-698）；全仓 `nickname` 检索仅命中 contract 定义与测试里的 `nicknameCandidates: []` 初始化（StructuredEditor.tsx:157），用户既看不到也改不了。
  2. **字符集校验缺失**：文档要求 "ASCII letters, digits, spaces, hyphens, underscores"，我们只校验非空/去重（validation.rs:171-191），非法字符（如中文、`!`）会被原样写入 TOML。
- 实现面：`StructuredEditor.tsx`（新增列表输入）＋ `src-tauri/src/domain/agents/validation.rs`（新增字符集规则，可复用 issue code 机制）；model/DTO/contract 均已就位，无需改动。

### 2.3 `mcp_servers` / `skills.config` / 其他 config.toml 键 — 只有"透传 + 原样保留"，没有可编写的结构化支持（🟡）

文档原文（docs L244-247、L287）：

> Codex loads these files as configuration layers for spawned sessions, so custom agents can override the same settings as a normal Codex session config. …
> You can also include other supported `config.toml` keys in a custom agent file, such as `model`, `model_reasoning_effort`, `sandbox_mode`, `mcp_servers`, and `skills.config`.

现状是三条互不衔接的半通路径：

1. **模板写入路径（可写、不可见）**：`CodexOverride.extra_toml`（model.rs:81-83）在 render 时合并进文档（codex.rs:147、merge_extra_toml codex.rs:170-182），校验层保证片段可解析且不覆盖 7 个保留顶层键（validation.rs:131-157、model.rs:89-97）。但 `extra_toml` 只有内置模板会填：`docs_researcher.json:26`（`[mcp_servers.openaiDeveloperDocs]`）、`browser_debugger.json:26`（`[mcp_servers.chrome_devtools]` 含 `startup_timeout_sec`）、`ui_fixer.json:25`（`[[skills.config]]`）。前端没有任何 `extraToml` 输入（全仓 `extraToml` 检索仅命中 contracts:24-25 与测试），用户只能在预览 diff 里看到结果，不能编写或修改。
2. **编辑保留路径（不丢、不露）**：parse 时未知表**不**进入 draft（codex.rs:65-68 显式 `extra_toml: None`），只把键名收进 `preserved_fields`（codex.rs:72-77）；写回时以现有文件字节为 render 基底从而原样保留（codex.rs:100-117；服务层 preview 总是读现有文件并传入 agents.rs:525、agents.rs:560）。但 `preservedFields` 跨过 IPC 后前端从未消费（仅 contracts:256 定义），用户不知道文件里还有被保留的 `mcp_servers`。
3. **模板另存路径（丢数据）**：导入原生文件后"保存为个人模板"只序列化 `AgentDraft`（dto/mod.rs:49-52），而导入产生的 draft 里 `extra_toml` 为 None（codex.rs:68），因此**经模板中转会丢掉 `mcp_servers`/`skills.config` 等未建模表**。直接写回原文件则不丢（路径 2）。

- 实现面（若要补齐）：最小方案是给 `extraToml` 加编辑器 UI（`StructuredEditor.tsx`）并在导入 parse 时把未知表回填进 `extra_toml`（`codex.rs` parse，注意与 original_bytes 保留路径二选一避免重复）；结构化方案则需 model.rs（新增 `McpServerConfig`/`SkillConfig` 结构）→ codex.rs parse/render → contracts/index.ts → StructuredEditor.tsx 全链路，以及 `tests/fixtures/` contract 测试同步。文档明言键面开放（"other supported config.toml keys"、"the format may evolve"，docs L246-247、L287），结构化枚举不可能穷尽，`extra_toml` 逃生舱 + UI 是与文档语义匹配的形态。

### 2.4 项目作用域 `.codex/agents/` — 发现与安装均不支持（❌）

文档原文（docs L240-242）：

> To define your own custom agents, add standalone TOML files under `~/.codex/agents/` for personal agents or `.codex/agents/` for project-scoped agents.

- 断链位置：整条链路都没有"项目作用域"概念。
  - 路径解析：每平台只有一个根 = 默认 `~/.codex/agents`（model.rs:24-30、paths.rs:43）或单一用户覆盖目录（paths.rs:38-53）；覆盖是**替换**默认目录而非新增第二作用域（paths.rs:55-70），且平台检测始终绑定 `~/.codex`（paths.rs:110-116）。
  - 清点扫描：`scan_installed_agents` 只遍历该单一根（agents.rs:135-146，WalkDir 深度 16、按扩展名过滤 agents.rs:159-164）。
  - 契约与 UI：`PlatformDirectory` 只有 `userOverride`/`default` 二源（contracts:133-139），设置页也是"每平台一个目录"（`src/features/settings/components/SettingsPage.tsx:74`）。
- 实现面（最大的一项）：`paths.rs`（多根解析 + 项目根输入来源）、`domain/agents`（目录/来源模型增加 scope）、`agents.rs`（扫描与安装目标选择）、`dto/mod.rs` + `contracts/index.ts`（PlatformDirectory/TargetSelection 增加 scope）、设置页与安装向导 UI、`tests/fixtures/` 同步。桌面 App 还需要"当前项目"概念（选择项目目录），属产品级决策。
- 备注（推测，非文档结论）：MEMORY 中"先集中 Codex 单平台"的方向下，这是把 App 从"个人 agent 管理器"扩展成"项目 agent 管理器"的分水岭，建议先立 ADR 再动。

### 2.5 内置 agent 重名遮蔽提示（❌，信息性）

文档原文（docs L234-238、L276）：

> Codex ships with built-in agents: `default` … `worker` … `explorer` …
> If a custom agent name matches a built-in agent such as `explorer`, your custom agent takes precedence.

- 断链位置：命名校验只有字符规则（validation.rs:9-36），没有内置名列表；用户把 agent 命名为 `explorer`/`worker`/`default` 时不会得到"将遮蔽内置 agent"的提示。这不是格式错误（Codex 允许且明确定义了优先级），所以合理形态是 **warning 级 ValidationIssue**（`ValidationSeverity::Warning` 已存在，model.rs:185-190，目前全库仅用 Error，validation.rs:193-201）。
- 实现面：`validation.rs` 加一条 warning 规则即可；前端已能渲染校验问题列表。

## 3. 范围外项（codex 全局配置，非 agent 文件字段）

以下项文档写明属于全局/调用期，不进 agent 编辑器范围；记录在此免得以后重查：

- `[agents].max_threads` — 并发 agent 线程上限，默认 6（docs L265、L272）。
- `[agents].max_depth` — 嵌套深度，默认 1（docs L142-144、L266、L273）。
- `[agents].job_max_runtime_seconds` — CSV 批量 job 单 worker 默认超时，未设时 1800s（docs L267、L274、L437）。
- `[agents].interrupt_message` — 中断时是否记录模型可见消息，默认 true（docs L268、L275）。
- `sqlite_home` — agent job 状态 SQLite 存放位置（docs L438）。
- 全局设置的载体与优先级：`~/.codex/config.toml` 及项目 `.codex/config.toml` 的 `[agents]` 块（docs L261-262、L336-342、L444-450）。
- `spawn_agents_on_csv` 工具调用参数（experimental）：`csv_path`、`instruction`、`id_column`、`output_schema`、`output_csv_path`、`max_concurrency`、`max_runtime_seconds`，以及 worker 必须调用的 `report_agent_job_result`（docs L398-417）。这些是运行期工具入参，不是 agent 文件配置。
- 调用期继承语义："Subagents inherit your current sandbox policy / the permission mode selected beneath the composer"（docs L207-227）——agent 文件里的 `sandbox_mode` 是对它的**每 agent 覆盖**（docs L230），覆盖本身我们已支持（见速览表）。
- 模型选型与触发/编排指引（docs L103-126、L79-101、L148-199）——提示词层面的使用建议，非配置。

注：agent 文件既然是"配置层"（docs L244-247），理论上也能写 `[agents]` 等全局键；我们的 `extra_toml` 通道不禁止（它只保留 7 个顶层键，model.rs:89-97），行为上与文档一致。

## 4. 存疑 / 文档含糊处

1. **`name` 的字符集与长度约束文档未定义**。文档只说 `name` 是标识（docs L282、L289-291），示例均为小写下划线风格；昵称一节反而定义了字符集（docs L303-304）。我们自定的跨平台规则更严：2–64 位、小写字母开头、仅小写/数字/`-`/`_`、分隔符不得连续或收尾（validation.rs:9-36）。风险：一个对 Codex 本身合法（比如含大写）的原生文件能被 parse 与清点（codex.rs:54、agents.rs:178-180），但进入编辑→预览会被 `agent.invalid_name` 拦下（preview 先跑 `validate_agent_draft`，agents.rs:462-465）。是否放宽属产品决策，此处仅记录（推测成分：Codex 对 name 的真实接受范围未经文档证实）。
2. **文件名 vs `name` 的耦合**。文档：文件名匹配只是"最简约定"，`name` 字段才是 source of truth（docs L289-291）。我们新装强制文件名 = `{logical_name}.toml`（agents.rs:513-518、codex.rs:159），导入写回保持原路径且禁止改名（agents.rs:507-511、agents.rs:552-557）。行为与文档兼容（更严格），但"文件名≠name"的外部文件在我们这会以 `name` 为准显示、以原文件名存续——无用户可见说明。
3. **可选字段"继承父会话"的语义对 `nickname_candidates` 不明**（docs L255-257 把它与 model 等并列说 "inherit from the parent session when you omit them"，但昵称是 presentation-only，docs L300-301，继承什么并不清楚）。
4. **`sandbox_mode` 的完整取值集**本文档从未枚举，只在示例出现 `read-only`/`workspace-write`（docs L351、L473）；我们 UI 的第三档 `danger-full-access`（StructuredEditor.tsx:131-136）来自 Codex config reference（外部来源，StructuredEditor.tsx 注释 62-68 同类做法），非本快照可证。
5. **reasoning effort 与模型的支持矩阵缺失**。文档反复用 "when the selected model supports it"（docs L130-138）但没有给矩阵；前端的每模型档位表（StructuredEditor.tsx:69-77）自注来源为官方 models 页 + config reference（注释 StructuredEditor.tsx:62-68），属外部快照，需随模型迭代维护。
6. **`mcp_servers` 子表结构只有示例**（`url`、`startup_timeout_sec`，docs L388-390、L480-483），无完整 schema；`[[skills.config]]` 同（`path`、`enabled`，docs L497-500）。若做结构化建模需另找 config reference 佐证。
7. **格式稳定性**：文档自述 "the format may evolve as authoring and sharing mature"（docs L247），适配器 `CONTRACT_VERSION = "codex-custom-agent-2026-07"`（codex.rs:17）的滚动更新机制因此是必要设计。

## 5. 附录：`none` 思考档位查证（2026-08-03，联网核实原始来源）

解决 §1 中 `model_reasoning_effort` 缺 `none` 档的取证。三层来源结论不同：

1. **Codex config reference**（learn.chatgpt.com/docs/config-file/config-reference）：`model_reasoning_effort` 只列 `minimal | low | medium | high | xhigh`，**不含 `none`**；`none` 只在 `plan_mode_reasoning_effort` 键上有文档。
2. **CLI 解析器**（openai/codex `codex-rs/protocol/src/openai_models.rs` @ main）：`ReasoningEffort` 枚举含 `None`，且 FromStr 对未知非空字符串放行为 `Custom`——写 `"none"` 是合法配置。
3. **API 模型页**（developers.openai.com/api/docs/models/*，逐页引文）——真正的支持矩阵：
   - gpt-5.6 家族：`none, low, medium, high, xhigh, max`（picker 另有 `ultra`，learn.chatgpt.com/docs/models）
   - gpt-5.5：`none, low, medium, high, xhigh`
   - gpt-5.4 / 5.4-mini：`none（API 默认）, low, medium, high, xhigh`
   - gpt-5.3-codex：`low, medium, high, xhigh`（无 none/minimal）
   - `minimal` 在所有现行模型页均未出现——事实上已是遗留值；CLI 自带模型目录（codex-rs/models-manager/models.json）的 picker 档从不暴露 `none`/`minimal`。

**采取的对策**（已实现）：编辑器每家族档位表改为与 API 模型页逐字对齐（5.6 加 none/max/ultra；5.5/5.4 加 none 去 minimal；5.3 去 minimal 补 xhigh）；未知模型的兜底档位表保持 config reference 基线 `minimal..xhigh` 不变（该文档不含 none，宁保守）。已存的档外取值仍会作为额外选项保留，不会静默改写用户数据（StructuredEditor.tsx 既有机制）。
