# 技术设计：内置模板优先与永久删除确认（修订）

## 1. 设计目标

在保留已有模板身份和删除安全边界的前提下：

1. 让 `code_mapper` 固定为第一项和默认项，其他内置模板随后显示，`custom-blank` 显示在最后；
2. 将单文件删除改为用户明确确认后的永久删除；
3. 从删除路径中移除备份、恢复和保留清理复杂度，同时不削弱路径、revision 和跨平台边界；
4. 不影响安装/更新写入路径已有的备份机制。

本修订继续使用同一任务：模板排序和删除确认同属 agents 功能域，必须一起完成跨前后端验收。

## 2. 关键决策

### D1：默认模板与首项使用同一常量

`CreatePage` 将按以下规则派生显示顺序：

```text
[code_mapper]
-> [all templates except code_mapper/custom-blank, preserving backend order]
-> [custom-blank]
```

`DEFAULT_TEMPLATE_ID = "code_mapper"` 同时控制初始选中值和首项排序，避免默认项与视觉首项漂移。其他内置模板保持原相对顺序，“自定义”始终是最后一个选项。

### D2：保留 preview/token，删除 delete-specific backup/recovery

永久删除仍是用户文件 mutation；不能退化为前端提交路径或单阶段 `sourceId` 删除。

```text
sourceId + expectedRevision
  -> preview_agent_delete
  -> short-lived single-use DeletePlanToken + trusted display facts
  -> Radix explicit confirmation
  -> commit_agent_delete(token)
  -> revalidate root/path/revision -> remove -> sync -> verify absent
```

保留 token 的原因是：确认内容和实际删除目标必须绑定后端可信的 source、平台、根目录、路径和 revision。删除不再创建 backup bytes、prepared manifest、SQLite recovery record、recovery directory、ordinary backup metadata 或 delete retention work。

### D3：永久删除后的不确定性诚实呈现

在 `remove_file` 之前，任一安全、并发或权限错误都确保不删除文件。`remove_file` 返回成功后，如果 parent sync 或 absence verification 失败，系统无备份可回滚：

- 返回稳定的 verification error + `Refresh` recovery；
- UI 显示“删除结果未能确认，请刷新列表核实”；
- 不声称文件仍存在，也不把这次操作伪造为成功；
- 不泄露绝对路径或底层错误。

这是移除备份后的明确产品取舍；弹窗会预先说明“删除后无法恢复”。

### D4：复用现有视觉系统，不调用 Open Design

`DeleteAgentDialog` 已使用 Radix、`rounded-xl`、`--surface`/`--border` token、danger button、焦点锁定和可访问状态。需求是收缩已有界面，而不是探索新视觉方向，因此不使用 Open Design：

- 移除“自动创建备份”“保留策略”“在 Finder 中查看备份”的复制和动作；
- 描述替换为永久删除提示；
- 保留名称、真实平台、安全路径标签、单平台范围、取消和危险确认按钮；
- 维持 previewing/ready/committing/failed 可判别状态和关闭矩阵。

## 3. 跨层数据流

```text
AgentSourceCard
  -> usePreviewAgentDelete
  -> appIpc.previewAgentDelete({ sourceId, expectedRevision })
  -> preview_agent_delete command
  -> AgentApplicationService.preview_agent_delete
  -> SourceRegistry + safe existing-file resolver + revision comparison
  -> DeletePlanStore.create
  <- DeleteAgentPreview

DeleteAgentDialog (explicit permanent-delete confirmation)
  -> useCommitAgentDelete
  -> appIpc.commitAgentDelete(deletePlanToken)
  -> commit_agent_delete command
  -> AgentApplicationService.commit_agent_delete
  -> DeletePlanStore.take(single-use)
  -> BatchTransactionCoordinator.commit_delete_without_backup
     -> repeat root/path/revision preflight
     -> remove_file
     -> sync parent directory
     -> verify target is NotFound
  -> SourceRegistry.remove(sourceId)
  -> best-effort imported_sources cleanup
  <- DeleteAgentResult
  -> invalidate inventory only after success
```

## 4. IPC 与领域合同

Rust 使用 serde camelCase，TypeScript 通过 Zod 镜像并以共享 fixture 锁定。

### 4.1 Preview request

```text
PreviewAgentDeleteRequest
- sourceId: string
- expectedRevision: string
```

### 4.2 Preview response

```text
DeleteAgentPreview
- token: DeletePlanToken
- expiresAtMs: number
- sourceId: string
- platform: AgentPlatform
- targetPathLabel: string      # display-only safe label
- currentRevision: string
```

删除预览不再返回 `willCreateBackup`。

### 4.3 Commit request / response

```text
CommitAgentDeleteRequest
- deletePlanToken: DeletePlanToken

DeleteAgentResult
- operationId: string
- sourceId: string
- platform: AgentPlatform
- targetPathLabel: string
```

结果不再包含 `backupId`、`recoveryId`、`warnings`、绝对路径或文件内容。现有通用 recovery IPC 保留给非删除写入流程，不从本任务中移除。

## 5. 后端设计

### 5.1 Delete plan 和预检

`DeletePlanStore` 继续保存后端解析的 source ID、平台、preview root、target 和 revision，使用 10 分钟 TTL 与单次消费。commit 先 consume token，再验证：

- 当前 registry source 与 plan 完全一致；
- 当前平台 root 与 plan root 一致；
- target 是 root 内存在的普通文件；
- target 及祖先路径不存在 symlink/escape；
- 当前 bytes revision 与 plan revision 一致。

前端始终无法提交路径，也不能复用失败 token。

### 5.2 无备份删除事务

删除事务从现有 coordinator 中抽出不依赖 backup root/manifest/database 的聚焦路径：

```text
preflight
-> final safe-path / symlink / revision check
-> remove_file
-> sync parent directory
-> symlink_metadata(target) == NotFound
```

`remove_file` 之前的失败返回 typed error，文件不得被 mutation。`remove_file` 成功后的 sync/verification failure 返回 verification error + Refresh；不尝试用任何副本恢复。

现有 `commit` 写入路径及其 backup manifest、SQLite metadata、retention 和 recovery 代码不得被删除或重构。

### 5.3 派生状态与日志

成功并验证删除后：

1. 从 `SourceRegistry` 移除 source；
2. best-effort 按 path hash 清理 `imported_sources`；
3. 派生清理失败仅记录脱敏 warning，不能反转已验证的磁盘删除。

日志记录 operation ID、operation、platform、source ID/path hash、安全标签、阶段、outcome 和 error code。不得写入 delete request payload、绝对路径、文件 bytes 或 prompt 内容。

## 6. 前端设计

### 6.1 状态和关闭行为

保留既有判别状态：

```text
closed
previewing
ready(preview)
committing(preview)
failed(message, nextAction)
```

`ready` 只在后端预览成功后出现。commit 发出后 token 已消费；failed 只能 Refresh 或 Repreview，不能回到旧 token 的 ready。

### 6.2 文字与操作

确认 dialog 展示：

- 标题：`删除 {name}？`
- 说明：`删除后无法恢复。`
- 安全事实：智能体、真实来源平台、安全文件标签、单平台范围；
- 取消与 `确认删除` danger action。

移除所有备份/恢复/保留策略/Finder 入口。成功反馈改为“已删除”；删除后验证错误显示安全刷新指引。

## 7. 兼容性与回滚

- `code_mapper` ID 和内容不变；它固定为首项和默认项，其他内置模板相对顺序不变。
- 删除 command 名不变，但 DTO 移除 backup/recovery fields；前后端、fixture 和测试必须同步更新。
- 不修改安装/更新的 write plan、backup 或 recovery contract。
- 回滚本修订时，恢复 delete DTO、transaction 和 UI 的 backup/recovery 链路；既有已创建的旧删除备份不做清理或 mutation。

## 8. 风险与缓解

| 风险 | 缓解 |
| --- | --- |
| 用户误删后无法恢复 | Dialog 明确说明永久删除，确认动作使用 danger 样式，取消默认可达 |
| preview 后文件变化 | commit 再检 root/path/revision，token 单次消费 |
| 前端路径注入或跨平台误删 | 只接受 sourceId/revision 与 token，后端从 registry 解析路径 |
| remove 后 sync/verify 异常 | 不虚假报告成功/未删，返回刷新指引 |
| 意外删除其他写入流程保护 | 回归测试明确写入备份/recovery 不受删除改动影响 |
| UI 视觉漂移 | 复用已有 Radix、Button、surface/border token，不引入新设计系统 |
