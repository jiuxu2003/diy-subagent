# ADR-0001: Codex 项目作用域 agent 目录（双作用域模型与当前项目切换器）

- 状态：已接受（2026-08-04）
- 修订：2026-08-04 —— 「当前项目」切换入口由设置页卡片改为顶栏项目切换器
  （全平台常显、仅首页），设置页「当前项目」卡片移除；见 GitHub Issue #12。
- 关联：GitHub Issue #9

## 背景

Codex 官方文档定义了两个自定义 agent 作用域：个人作用域 `~/.codex/agents/`
与项目作用域 `<project>/.codex/agents/`。本应用此前只支持个人作用域——每个
平台恰好一个根目录（默认路径或用户覆盖，二选一），清点扫描、安装写入、删除
与目录监听都建立在"单根"假设上。

桌面 App 没有"当前工作目录"概念，引入项目作用域必须先回答两个问题：

1. 作用域如何建模（契约与目录解析层怎么表达第二个根）；
2. "当前项目"从哪里来（产品级决策）。

## 决策

### 1. 双作用域模型：`personal` + `project`

- 新增枚举 `DirectoryScope { Personal, Project }`，贯穿目录解析
  （`PlatformDirectory`）、清点（`DiscoveredAgent`）、安装目标
  （`TargetSelection` / `PreviewTarget` / 写入与删除计划）全链路。
- `personal` 作用域保持既有语义：默认 `~/.<platform>/agents`，可被用户覆盖
  （`DirectorySource::UserOverride`）。
- `project` 作用域的根目录恒为 `<当前项目>/<platform 相对根>`（Codex 即
  `<当前项目>/.codex/agents`），来源标记为 `DirectorySource::Project`，
  **不支持**用户覆盖——它由"当前项目"唯一推导，避免出现第三种路径来源。
- 与"先集中 Codex 单平台"的方向一致，项目作用域目前**仅对 Codex 开放**；
  作用域模型本身平台无关，后续放开 Claude（`.claude/agents/`）等平台时只需
  调整解析层的白名单。

### 2. 当前项目切换器（单一当前项目 + 最近项目列表）

- 用户在设置页手动选择一个项目根目录；App 在 SQLite 中持久化**最近项目列表**
  （上限 10 条）并以其中一条为"当前项目"。
- 同一时刻至多一个当前项目。清点、安装、删除、目录监听均只作用于当前项目的
  `.codex/agents/`；切换当前项目会作废未提交的安装预览（与更改平台目录覆盖
  的既有行为一致）。
- 不选择"多项目并行注册表"：清点列表与安装向导的复杂度显著增加，而主流工作
  方式是同一时间聚焦一个项目；最近项目列表已覆盖快速切换需求。
- 不选择"安装时临时选目录"：无法支撑已装 agent 的项目作用域清点，价值大打
  折扣。

### 3. 安全与不变式

- 项目根目录必须是已存在的真实目录（拒绝符号链接），沿用 `ensure_safe_root`
  校验；`<项目>/.codex/agents` 缺失视为正常状态，安装确认后创建。
- 两阶段安装/删除的预检在提交前按 `(platform, scope)` 重新解析根目录并与
  计划中的根比对，当前项目变化会使已有计划失效。
- 同批安装允许同一平台的不同作用域各出现一次（去重键从 `platform` 变为
  `(platform, scope)`）；同名 agent 在个人与项目作用域并存不视为冲突，
  同一 `(platform, scope)` 内重名才是冲突。

## 影响

- IPC 契约：`PlatformDirectory`/`DiscoveredAgent`/`TargetSelection`/
  `PreviewTarget` 增加 `scope` 字段；新增 `ProjectContext` 契约与
  `get_project_context` / `choose_project_root` / `set_project_root` /
  `clear_project_root` 命令。
- 数据库迁移升至 v2，新增 `project_roots` 表（路径、是否当前、最近使用时间）。
- 设置页新增"当前项目"卡片；安装向导中 Codex 目标可选择安装位置
  （个人 / 当前项目）；已安装列表为项目作用域来源加"项目"标识。
