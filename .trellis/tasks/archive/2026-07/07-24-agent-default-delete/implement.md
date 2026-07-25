# 执行计划：内置模板优先与永久删除确认（修订）

## 1. 实施原则

- 本次是已提交删除功能的需求修订：先收缩合同和后端删除事务，再删除 UI 备份入口，最后调整模板排序。
- 保留删除 preview/token、可信 registry、安全路径、revision、symlink、跨平台边界和无乐观刷新规则。
- 只移除 delete-specific backup/recovery；不得影响 install/update 写入流程的 backup、manifest、SQLite metadata、retention 与 recovery 行为。
- 复用现有 UI 组件和 design token；不新增依赖、不需要 Open Design、不生成替代视觉资产。
- 每个阶段先运行聚焦测试；任何 `remove_file` 后的异常必须以永久删除语义诚实呈现。

## 2. 有序实施清单

### Step 1：修订删除合同和共享 fixture

- [ ] 删除 `DeleteAgentPreview.willCreateBackup`。
- [ ] 将 `DeleteAgentResult` 收缩为 `operationId`、`sourceId`、`platform`、`targetPathLabel`。
- [ ] 删除 delete-specific `backupId`、`recoveryId`、warning enum、相关 response mapping 和 UI type usage。
- [ ] 仅在删除 contract fixture 中移除对应字段；保留其他写入 contract 的 backup/recovery 字段与 fixture。
- [ ] Rust DTO 序列化和 TypeScript Zod 继续解析同一 sanitized fixture。

**Review gate A**：Rust DTO 与 Zod contract tests 同时通过，且无法从 delete IPC 取得 backup/recovery 信息。

### Step 2：保留安全 preflight，移除删除备份准备

- [ ] 保留 `DeletePlanStore` 的 TTL、UUID token、防篡改、单次消费与 StoredDeletePlan 的可信字段。
- [ ] 保留 preview/commit 的 registry、root、existing regular file、target/ancestor symlink 和三类 revision 检查。
- [ ] 将 delete transaction 从 backup/manifest/SQLite recovery/retention 中拆离：删除时不得创建 operation backup directory、备份 bytes、manifest 或 backup record。
- [ ] 保留现有 write transaction 的 backup code，避免影响 install/update。
- [ ] `remove_file` 前任一失败应不修改文件；`remove_file` 成功后 sync/absence verification 失败不回滚，返回 typed verification error + Refresh。
- [ ] 更新事务 fault tests，删除旧的 delete rollback/recovery assertions，增加“无 delete backup artifact”和“删除后验证不确定”的断言。

**Review gate B**：delete-focused Rust tests 使用真实临时文件，并证明 delete 不生成 backup/manifest/recovery records；写入路径回归仍证明 backup 机制保留。

### Step 3：收缩 service、派生状态和 command wiring

- [ ] `preview_agent_delete` 返回可信展示事实但不声明 backup。
- [ ] `commit_agent_delete` 保留成功后 registry remove 与 best-effort imported source cleanup。
- [ ] 派生索引清理失败仅脱敏日志，不在 delete response 中暴露 internal warning/backup 信息。
- [ ] 删除路径不再创建或返回 recovery ID，删除 dialog 不再调用 reveal recovery IPC。
- [ ] 保留全局 `reveal_recovery_directory` command，除非证明它只被删除使用；安装/更新恢复能力不可被误删。
- [ ] 为 delete 的 pre-remove failures、post-remove verification error、跨平台边界与日志脱敏补齐测试。

### Step 4：调整永久删除确认 UI

- [ ] 保持 feature-local `DeleteAgentDialog`、Radix Dialog、现有 class/token 和 `Button variant="danger"`；不使用 Open Design 生成新 UI。
- [ ] 将说明改为“删除后无法恢复”，移除备份/保留策略/Finder 文案和操作。
- [ ] 保留真实平台、安全路径标签和单平台范围事实。
- [ ] 成功反馈只表达“已删除”；无 backup/recovery action。
- [ ] 将 post-remove verification error 映射为安全、可理解的 Refresh 提示。
- [ ] 回归 previewing/ready/committing 的 Escape、overlay、close、取消、焦点恢复、Enter、pending disabled 和旧 token 不复用。

### Step 5：将默认架构专家置首、自定义模板置尾

- [ ] 将 `CreatePage` 排序改为：`code_mapper` 第一，其他非 `custom-blank` 内置模板保持后端相对顺序，`custom-blank` 最后。
- [ ] 让 `DEFAULT_TEMPLATE_ID = "code_mapper"` 同时作为默认选中项与排序首项，首次渲染仍完整加载其草稿。
- [ ] 更新 CreatePage 测试，覆盖 `code_mapper` 第一且默认、其他内置模板相对顺序、自定义最后、可切换和导入模式不变。

### Step 6：规范和最终验证

- [ ] 更新 `.trellis/spec/backend/quality-guidelines.md` 的 delete scenario，移除 delete backup/recovery contract，记录永久删除后的 verification 语义。
- [ ] 更新 task research/PRD/design/implement，确保无过时的 delete backup 要求。
- [ ] 搜索 delete-specific `backupId`、`recoveryId`、`willCreateBackup`、backup warning 和 Finder 文案，区分应保留的 write-flow 引用与应删除的 delete-flow 引用。
- [ ] 检查修改文件 LSP/lens diagnostics。
- [ ] 运行聚焦、全量前端与 Rust 质量门禁。

## 3. 预计涉及文件

### 模板排序

- `src/features/agents/components/CreatePage.tsx`
- `src/features/agents/components/CreatePage.test.tsx`

### 删除合同和前端

- `src/contracts/index.ts`
- `src/contracts/index.test.ts`
- `tests/fixtures/delete-agent-contract.json`
- `src/lib/ipc/client.ts`
- `src/features/agents/hooks/useAgents.ts`
- `src/features/agents/components/DeleteAgentDialog.tsx`
- `src/features/agents/components/HomePage.tsx`
- `src/features/agents/components/HomePage.test.tsx`

### 删除后端

- `src-tauri/src/domain/agents/delete_plan.rs`
- `src-tauri/src/dto/mod.rs`
- `src-tauri/src/infrastructure/delete_plan_store.rs`
- `src-tauri/src/infrastructure/transaction.rs`
- `src-tauri/src/infrastructure/database/mod.rs`
- `src-tauri/src/services/agents.rs`
- `src-tauri/src/commands/mod.rs`
- `src-tauri/src/lib.rs`

最终范围以符号分析为准；不得为了删字段而删除仍被 write flow 使用的共享 recovery/backup 代码。

## 4. 验证命令

### 聚焦前端

```bash
npm test -- \
  src/features/agents/components/CreatePage.test.tsx \
  src/features/agents/components/HomePage.test.tsx \
  src/contracts/index.test.ts
npm run lint
npm run typecheck
```

### 聚焦后端

```bash
cargo test --manifest-path src-tauri/Cargo.toml delete
cargo test --manifest-path src-tauri/Cargo.toml safe_path
cargo test --manifest-path src-tauri/Cargo.toml dto
```

### 全量门禁

```bash
npm run lint
npm run typecheck
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml \
  --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --all-features
npm run test:e2e
```

## 5. 风险与回滚点

| 阶段 | 风险 | 回滚点 |
| --- | --- | --- |
| 合同 | 前后端仍期待 backup/recovery 字段 | fixture 与 DTO/Zod tests 通过前不接 UI |
| 事务 | 删除改动误伤 write-flow backup | delete 与 write backup 回归测试同时通过前不提交 |
| 永久删除 | 后删除验证异常被错误展示为成功/未删 | fault test 锁定 Refresh-only 语义 |
| UI | 用户不了解不可恢复性或确认被绕过 | dialog 文案、关闭矩阵和焦点测试通过前不完成 |
| 排序 | 自定义未置尾或默认草稿漂移 | CreatePage 顺序/完整草稿测试通过前不完成 |

若最终门禁失败，回退到最新可通过的 review gate；不得以恢复旧 delete backup 的方式掩盖永久删除语义错误。
