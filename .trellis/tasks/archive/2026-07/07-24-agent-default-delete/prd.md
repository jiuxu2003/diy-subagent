# 优化默认智能体与永久删除确认（修订）

## Goal

让用户在新增子智能体时首先看到并默认加载“代码库架构梳理专家”，其余内置模板随后展示，“自定义”空白模板放在最后；同时将单个原生来源的删除改为**明确确认后的永久删除**，不再为删除动作自动创建备份或提供恢复入口。

## Confirmed Facts

- `CreatePage.tsx` 当前将 `code_mapper` 设为默认模板，并把 `custom-blank` 移到最后，但其他模板仍按后端顺序展示，导致“浏览器调试员”位于首项、默认选中的 `code_mapper` 位于第二项。
- `code_mapper` 已是现有内置模板，显示名为“代码库架构梳理专家”，其 ID、开发者指令、描述、风险和 Codex 默认配置必须保持不变。
- 当前删除流程已使用后端 preview/token/commit、可信 `SourceRegistry`、revision 校验和安全路径解析；这些机制不依赖删除备份，应继续保留。
- 当前 `DeleteAgentDialog` 已使用 Radix Dialog、设计 token、danger button、焦点管理和键盘关闭行为，适合直接收缩为永久删除确认界面；无需生成新的视觉方案。
- 当前删除实现额外创建 backup bytes、manifest、SQLite backup 索引、恢复目录和 Finder 入口。这些只属于删除动作，和现有安装/更新写入路径所需的备份保护应当分离处理。

## Requirements

### R1：架构专家置首，自定义模板置尾

- `code_mapper` 必须是模板列表第一项，也是首次进入新增页时的默认模板，并完整加载其名称、描述、开发者指令和 Codex 默认配置。
- 除 `code_mapper` 与 `custom-blank` 外的内置模板保持后端返回的相对顺序并显示在中间；`custom-blank`（用户可见名“自定义”）必须是最后一项。
- 不改变模板 ID、模板内容、provenance、按 ID 获取模板或已有模板切换/导入流程。

### R2：永久删除前的明确确认

- 当前平台列表中的每张来源卡片保留键盘可达的“删除”入口；解析失败或只读但已注册、可安全读取的来源同样可删除。
- 点击删除后，必须先向后端请求预览，再展示确认弹窗；前端不得根据逻辑名称或任意路径自行推导删除目标。
- 弹窗复用现有 Radix Dialog 与 CC-Switch 风格，展示智能体名称、后端返回的真实平台、安全路径标签、仅当前平台文件的范围，以及“删除后无法恢复”的明确提示。
- 在 previewing/ready 阶段，取消、关闭按钮、Escape 和 overlay 关闭不得提交删除并应恢复焦点；committing 阶段禁止关闭和重复提交。
- 用户确认后执行永久删除；删除结果不提供“查看备份”或恢复目录入口。

### R3：保留删除安全边界，移除删除备份链路

- 删除 preview 仅接受 `sourceId` 与卡片的 `expectedRevision`；commit 仅接受短期、单次使用的 opaque delete token。
- 后端继续在 preview 和 commit 阶段验证 registry、当前平台根目录、安全路径、普通文件、symlink 风险和 revision；任何 commit 尝试仍会消费 token。
- 删除事务不再创建 backup bytes、backup manifest、SQLite backup 记录、恢复目录、delete-specific retention 或 delete-specific warning；删除响应不返回 `backupId`、`recoveryId` 或备份 warning。
- 在 `remove_file` 前发生的安全、权限、revision、根目录或路径错误必须阻止删除并维持原文件。
- `remove_file` 成功后，后端仍同步父目录并验证目标不存在；因为没有恢复副本，sync/verification 异常必须返回“删除结果未能确认、请刷新”的安全业务错误，不能声称文件仍在，也不能伪造删除成功。
- 删除已验证成功后移除对应 `SourceRegistry` 条目；`imported_sources` 是派生数据，清理失败只记录脱敏日志，不反转已验证的磁盘删除。
- 本次变更仅移除**删除流程**的自动备份和恢复功能；安装、更新等其他原生文件写入路径的既有备份保护不在范围内。

## Acceptance Criteria

- [ ] **AC1 / R1**：首次进入新增页时，`code_mapper` 严格位于第一项、处于选中状态并完整加载；其他内置模板随后显示，“自定义”（`custom-blank`）严格位于最后。
- [ ] **AC2 / R1**：切换任意内置模板和最后的“自定义”仍可正确加载草稿，导入编辑模式不受影响。
- [ ] **AC3 / R2**：当前平台每张来源卡片均有可键盘操作的删除入口；parse-invalid/read-only-but-readable 来源仍可发起预览。
- [ ] **AC4 / R2**：确认弹窗符合现有 token、圆角、danger button 和 Radix 焦点行为；显示名称、真实平台、安全路径标签、单平台范围与“删除后无法恢复”，不再显示备份、保留策略或 Finder 恢复入口。
- [ ] **AC5 / R2**：preview/ready 阶段的取消、Escape、关闭和 overlay 均不 commit；committing 阶段禁止关闭和重复提交，关闭后焦点恢复到删除入口。
- [ ] **AC6 / R3**：确认后仅删除当前卡片 `sourceId` 对应的原生文件；同名其他平台文件及 revision 保持不变；成功后才刷新 inventory。
- [ ] **AC7 / R3**：token 篡改、重复、过期，request/registry/current revision 冲突，root 变化，目标移动/缺失、路径逃逸或 symlink 风险均不会触发文件 mutation；失败重试必须重新 preview。
- [ ] **AC8 / R3**：删除路径不创建 delete-specific backup/manifest/SQLite recovery 记录、恢复目录或保留清理任务；成功结果不含 `backupId`、`recoveryId` 和 delete warning。
- [ ] **AC9 / R3**：`remove_file` 前失败时原文件保持不变；删除成功后同步和不存在验证均通过才返回成功。删除后验证无法确认时返回可理解的刷新提示，且不虚假声明文件状态。
- [ ] **AC10 / R3**：安装、更新等非删除写入路径的既有备份与恢复能力保持行为不变。

## Out of Scope

- 批量删除、跨平台同时删除同名来源、回收站、删除历史或应用内恢复。
- 删除后的自动备份、恢复目录、Finder 恢复入口、delete-specific manifest/SQLite recovery 索引和保留策略。
- 移除安装、更新或其他写入流程的既有备份保护。
- 改写 `code_mapper` 的模板内容、支持平台或模板 ID。
- 新增 npm/Cargo 依赖、数据库 schema migration、Cursor 兼容来源发现或对抗性纳秒级 TOCTOU 防护。

## Technical Notes

- 保留 `preview_agent_delete -> DeletePlanToken -> commit_agent_delete` 两阶段协议；删除确认由后端预览中的真实平台和安全路径标签驱动。
- 删除 preview 合同移除 `willCreateBackup`；删除 result 合同仅表达经验证的永久删除，不表达恢复能力。
- UI 继续使用仓库现有 `@radix-ui/react-dialog`、`Button variant="danger"` 和样式 token；不需要 Open Design 生成新的设计资产。
- 后端日志只记录 operation ID、平台、source ID 或 path hash、safe label、阶段、outcome 与 error code；不得记录绝对路径、文件内容、developer instructions 或原始 IPC payload。
