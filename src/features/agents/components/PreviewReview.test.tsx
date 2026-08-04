import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { PreviewBatch, TargetSelection } from "../../../contracts";
import { PreviewReview } from "./PreviewReview";

const preview: PreviewBatch = {
  token: "preview-token",
  expiresAtMs: 1_900_000_000_000,
  targets: [
    {
      platform: "claude",
      scope: "personal",
      targetPath: "~/.claude/agents/test-agent.md",
      nativeFormat: "markdownYaml",
      nativeContent: "---\nname: test-agent\n---",
      unifiedDiff: "+name: test-agent",
      currentRevision: null,
      willCreateDirectory: false,
      willCreateBackup: false,
      conflictDetected: false,
      validationIssues: [],
      capabilityIssues: [],
    },
  ],
  draftIssues: [],
};

const targets: TargetSelection[] = [
  { platform: "claude", scope: "personal", conflictAction: "fail" },
];

describe("PreviewReview", () => {
  it("surfaces draft-level warnings without blocking the commit", () => {
    render(
      <PreviewReview
        error={null}
        isCommitting={false}
        isRevealingRecovery={false}
        onBack={vi.fn()}
        onCommit={vi.fn()}
        onRevealRecovery={vi.fn()}
        preview={{
          ...preview,
          draftIssues: [
            {
              code: "agent.codex_builtin_shadowed",
              field: "logicalName",
              nativeField: "name",
              message:
                "「explorer」是 Codex 内置 agent，同名安装后会遮蔽内置行为（自定义优先）。",
              severity: "warning",
            },
          ],
        }}
        recovery={null}
        targets={targets}
      />,
    );

    expect(screen.getByText(/是 Codex 内置 agent/)).toBeVisible();
    expect(screen.getByRole("button", { name: "确认安装" })).toBeEnabled();
  });

  it("offers the backend-provided manual recovery directory action", async () => {
    const user = userEvent.setup();
    const onRevealRecovery = vi.fn();
    render(
      <PreviewReview
        error="批次写入失败，需要人工恢复。"
        isCommitting={false}
        isRevealingRecovery={false}
        onBack={vi.fn()}
        onCommit={vi.fn()}
        onRevealRecovery={onRevealRecovery}
        preview={preview}
        recovery={{
          action: "revealRecoveryDirectory",
          recoveryId: "operation-id",
        }}
        targets={targets}
      />,
    );

    await user.click(
      screen.getByRole("button", { name: "在 Finder 中显示恢复目录" }),
    );

    expect(onRevealRecovery).toHaveBeenCalledWith("operation-id");
  });
});
