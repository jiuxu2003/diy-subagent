# 修订调研：永久删除与模板排序

## 1. 已确认的当前实现

- `CreatePage` 已以 `code_mapper` 作为默认模板，并已将 `custom-blank` 移到末尾；但其余模板仍按后端顺序，当前实际显示为 `browser_debugger -> code_mapper -> ... -> custom-blank`，默认项与首项不一致。
- 删除 UI 已有 `DeleteAgentDialog`，使用 Radix Dialog、`rounded-xl`、现有 surface/border token、`Button variant="danger"`、Escape/overlay/close 防护和焦点恢复。这些已满足视觉与可访问性基础，无须 Open Design 新建界面。
- 删除后端已经具备可信 `SourceRegistry`、delete plan token、TTL、单次消费、revision、root、普通文件、target/ancestor symlink 校验以及单平台 source 边界。
- 当前 delete transaction 额外写入 backup bytes、prepared manifest、SQLite recovery metadata、backup retention，并返回 recovery/Finder 入口。该复杂度可以从 delete flow 移除。
- `BatchTransactionCoordinator` 同时服务 write flow；write flow 的 backup/rollback/recovery 不能因本次删除简化而被删除。

## 2. 修订后的产品决定

- `code_mapper` 固定为第一项和默认项；其他内置模板保持后端相对顺序；“自定义”仅指 `custom-blank`，固定为最后一项。
- 删除为永久删除：确认界面必须说明“删除后无法恢复”。
- 删除继续使用 preview/token/commit，防止前端路径注入、确认目标漂移和并发误删。
- 删除不创建 backup、manifest、SQLite recovery record、recovery directory 或 delete retention；结果不含 backup/recovery/warning 字段。
- 删除成功前仍必须 sync parent 并验证不存在；remove 后若验证无法确认，不存在回滚能力，必须返回 Refresh 指引且不伪造成功/未删除。

## 3. 删除边界

```text
sourceId + expectedRevision
  -> trusted preview (platform + safe label + revision + token)
  -> permanent-delete confirmation dialog
  -> token consume + root/path/revision preflight
  -> remove_file + parent sync + target absence verification
  -> registry remove + best-effort derived metadata cleanup
```

同名的 Claude、Codex、Cursor 其他来源不包含在 plan 中。parse-invalid/read-only-but-readable 来源仍可删除；编辑可用性不决定删除可用性。

## 4. 关键测试

- `code_mapper` 第一且默认完整加载、自定义模板最后、其他内置模板相对顺序和导入模式不回归。
- preview/ready 的取消、Escape、overlay、close 不 commit；committing 阻止关闭和重复提交。
- token 过期、篡改、重复和 request/registry/current revision 冲突均无 mutation。
- root 变化、目标缺失、target/ancestor symlink 和路径逃逸均被拦截。
- delete 不产生 backup/manifest/recovery directory/SQLite recovery record；非删除 write flow backup 仍可工作。
- remove 前失败原文件不变；remove 后 sync/verification failure 返回 Refresh-only 的不确定状态。
- 成功只影响当前 source/platform；派生 metadata cleanup 失败不反转已验证删除；日志无路径、内容、prompt 或 secret。
