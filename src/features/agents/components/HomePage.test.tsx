import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import deleteAgentContractFixture from "../../../../tests/fixtures/delete-agent-contract.json?raw";
import importAgentResultFixture from "../../../../tests/fixtures/import-agent-result-claude.json?raw";
import type {
  AgentDraft,
  AgentPlatform,
  DiscoveredAgent,
  PlatformDirectory,
} from "../../../contracts";
import {
  deleteAgentContractFixtureSchema,
  importAgentResultSchema,
  inventoryScanSchema,
} from "../../../contracts";
import { IpcError } from "../../../lib/ipc/client";
import { HomePage } from "./HomePage";

// Mock function constants avoid unbound-method references to appIpc members.
const ipcMocks = vi.hoisted(() => ({
  scanInstalledAgents: vi.fn(),
  importAgentForEditing: vi.fn(),
  previewAgentDelete: vi.fn(),
  commitAgentDelete: vi.fn(),
}));

vi.mock("../../../lib/ipc/client", async (importOriginal) => {
  const actual = await importOriginal<Record<string, unknown>>();
  return { ...actual, appIpc: ipcMocks };
});

function directory(
  platform: AgentPlatform,
  platformDetected: boolean,
): PlatformDirectory {
  return {
    platform,
    scope: "personal",
    absolutePath: `/Users/tester/.${platform}/agents`,
    source: "default",
    availability: platformDetected ? "ready" : "missing",
    platformDetected,
    canRead: platformDetected,
    canWrite: platformDetected,
  };
}

function discovered(
  platform: AgentPlatform,
  logicalName: string,
  overrides: Partial<DiscoveredAgent> = {},
): DiscoveredAgent {
  return {
    sourceId: `${platform}-${logicalName}`,
    platform,
    scope: "personal",
    logicalName,
    description: "Reviews the requested changes.",
    revision: `${platform}-rev-1`,
    pathLabel: `~/.${platform}/agents/${logicalName}.md`,
    parseStatus: "valid",
    ownership: "external",
    errorCode: null,
    compatibilityExposure: false,
    ...overrides,
  };
}

const allDirectories = [
  directory("claude", true),
  directory("codex", true),
  directory("cursor", false),
];

const scanWithSources = inventoryScanSchema.parse({
  inventoryRevision: "rev-1",
  directories: allDirectories,
  groups: [
    {
      logicalName: "code-reviewer",
      sources: [
        discovered("claude", "code-reviewer"),
        // Imported ownership must NOT surface a pill on the home card.
        discovered("codex", "code-reviewer", { ownership: "imported" }),
      ],
      hasConflict: false,
    },
    {
      logicalName: "docs-writer",
      sources: [discovered("claude", "docs-writer")],
      hasConflict: false,
    },
  ],
});

const scanWithClaudeOnly = inventoryScanSchema.parse({
  inventoryRevision: "rev-2",
  directories: allDirectories,
  groups: [
    {
      logicalName: "docs-writer",
      sources: [discovered("claude", "docs-writer")],
      hasConflict: false,
    },
  ],
});

const scanWithBrokenSources = inventoryScanSchema.parse({
  inventoryRevision: "rev-3",
  directories: allDirectories,
  groups: [
    {
      logicalName: "broken-agent",
      sources: [
        discovered("codex", "broken-agent", {
          parseStatus: "invalid",
          errorCode: "parseError",
        }),
      ],
      hasConflict: false,
    },
    {
      logicalName: "readonly-agent",
      sources: [
        discovered("codex", "readonly-agent", {
          parseStatus: "readOnlyUnsupported",
        }),
      ],
      hasConflict: false,
    },
  ],
});

const importResult = importAgentResultSchema.parse(
  JSON.parse(importAgentResultFixture),
);
const deleteContract = deleteAgentContractFixtureSchema.parse(
  JSON.parse(deleteAgentContractFixture),
);

function renderHomePage(
  platform: AgentPlatform,
  onImported: (draft: AgentDraft) => void = vi.fn(),
) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <HomePage onImported={onImported} platform={platform} />
    </QueryClientProvider>,
  );
}

afterEach(() => {
  vi.clearAllMocks();
});

describe("HomePage", () => {
  it("renders only the selected platform's sources as cards", async () => {
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);

    renderHomePage("codex");

    expect(
      await screen.findByRole("heading", { name: "code-reviewer" }),
    ).toBeVisible();
    expect(screen.getByText("~/.codex/agents/code-reviewer.md")).toBeVisible();
    expect(
      screen.queryByRole("heading", { name: "docs-writer" }),
    ).not.toBeInTheDocument();
  });

  it("keeps a healthy card clean and exposes edit plus delete actions", async () => {
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);

    renderHomePage("codex");

    expect(await screen.findByRole("button", { name: "编辑" })).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "删除 code-reviewer" }),
    ).toBeEnabled();
    // valid + imported sources carry no pill; these labels are retired.
    expect(screen.queryByText("可导入")).not.toBeInTheDocument();
    expect(screen.queryByText("已导入")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "查看文件" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Finder" }),
    ).not.toBeInTheDocument();
  });

  it("pills abnormal parse states and disables editing with a hint", async () => {
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithBrokenSources);

    renderHomePage("codex");

    expect(await screen.findByText("解析失败")).toBeVisible();
    expect(screen.getByText("只读")).toBeVisible();

    const editButtons = screen.getAllByRole("button", { name: "编辑" });
    expect(editButtons).toHaveLength(2);
    for (const button of editButtons) {
      expect(button).toBeDisabled();
    }
    expect(
      screen.getByRole("button", { name: "删除 broken-agent" }),
    ).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "删除 readonly-agent" }),
    ).toBeEnabled();
    expect(screen.getByTitle("该文件无法解析，暂不能编辑")).toBeInTheDocument();
    expect(
      screen.getByTitle("该文件为只读格式，暂不能编辑"),
    ).toBeInTheDocument();
  });

  it("shows the not-detected empty state for an undetected platform", async () => {
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);

    renderHomePage("cursor");

    expect(await screen.findByText("未检测到 Cursor")).toBeVisible();
    expect(screen.queryByText("点右上角 + 从模板开始")).not.toBeInTheDocument();
  });

  it("shows the no-subagent empty state for a detected platform", async () => {
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithClaudeOnly);

    renderHomePage("codex");

    expect(
      await screen.findByText("已安装 Codex，暂无 subagent"),
    ).toBeVisible();
    expect(screen.getByText("点右上角 + 从模板开始")).toBeVisible();
  });

  it("allows Escape during preview and ignores the stale preview result", async () => {
    const user = userEvent.setup();
    let resolvePreview!: (value: typeof deleteContract.preview) => void;
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete.mockImplementation(
      () =>
        new Promise((resolve) => {
          resolvePreview = resolve;
        }),
    );

    renderHomePage("codex");
    const deleteButton = await screen.findByRole("button", {
      name: "删除 code-reviewer",
    });
    await user.click(deleteButton);
    expect(await screen.findByText("正在检查文件状态…")).toBeVisible();

    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(deleteButton).toHaveFocus();
    });
    resolvePreview(deleteContract.preview);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(ipcMocks.commitAgentDelete).not.toHaveBeenCalled();
  });

  it("closes a ready preview through every safe action without committing", async () => {
    const user = userEvent.setup();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete.mockResolvedValue(deleteContract.preview);

    renderHomePage("codex");
    const deleteButton = await screen.findByRole("button", {
      name: "删除 code-reviewer",
    });
    const openReadyDialog = async (withKeyboard = false) => {
      if (withKeyboard) {
        deleteButton.focus();
        await user.keyboard("{Enter}");
      } else {
        await user.click(deleteButton);
      }
      expect(
        await screen.findByRole("dialog", { name: "删除 code-reviewer？" }),
      ).toBeVisible();
      expect(screen.getByText("Codex")).toBeVisible();
      expect(
        screen.getByText(deleteContract.preview.targetPathLabel),
      ).toBeVisible();
      expect(screen.getByText(/其他平台的同名智能体不受影响/)).toBeVisible();
      expect(screen.getByText("删除后无法恢复。")).toBeVisible();
    };
    const expectClosedWithFocus = async () => {
      await waitFor(() => {
        expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
        expect(deleteButton).toHaveFocus();
      });
    };

    await openReadyDialog(true);
    await user.click(screen.getByRole("button", { name: "取消" }));
    await expectClosedWithFocus();

    await openReadyDialog();
    await user.click(screen.getByRole("button", { name: "关闭删除确认" }));
    await expectClosedWithFocus();

    await openReadyDialog();
    await user.click(screen.getByTestId("delete-dialog-overlay"));
    await expectClosedWithFocus();

    await openReadyDialog();
    await user.keyboard("{Escape}");
    await expectClosedWithFocus();

    expect(ipcMocks.previewAgentDelete).toHaveBeenCalledTimes(4);
    expect(ipcMocks.previewAgentDelete).toHaveBeenLastCalledWith({
      sourceId: "codex-code-reviewer",
      expectedRevision: "codex-rev-1",
    });
    expect(ipcMocks.commitAgentDelete).not.toHaveBeenCalled();
    expect(ipcMocks.scanInstalledAgents).toHaveBeenCalledTimes(1);
  });

  it("commits the preview token before showing permanent-delete success", async () => {
    const user = userEvent.setup();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete.mockResolvedValue(deleteContract.preview);
    ipcMocks.commitAgentDelete.mockResolvedValue(deleteContract.result);

    renderHomePage("codex");
    await user.click(
      await screen.findByRole("button", { name: "删除 code-reviewer" }),
    );
    await user.click(await screen.findByRole("button", { name: "确认删除" }));

    expect(await screen.findByText("已删除。")).toBeVisible();
    expect(ipcMocks.commitAgentDelete).toHaveBeenCalledWith(
      "delete-plan-token",
    );
    expect(
      screen.queryByRole("button", { name: "在 Finder 中查看备份" }),
    ).not.toBeInTheDocument();
    await waitFor(() => {
      expect(ipcMocks.scanInstalledAgents.mock.calls.length).toBeGreaterThan(1);
    });
  });

  it("keeps backend delete success when inventory refresh fails", async () => {
    const user = userEvent.setup();
    ipcMocks.scanInstalledAgents
      .mockResolvedValueOnce(scanWithSources)
      .mockRejectedValueOnce(new Error("refresh failed"));
    ipcMocks.previewAgentDelete.mockResolvedValue(deleteContract.preview);
    ipcMocks.commitAgentDelete.mockResolvedValue(deleteContract.result);

    renderHomePage("codex");
    await user.click(
      await screen.findByRole("button", { name: "删除 code-reviewer" }),
    );
    await user.click(await screen.findByRole("button", { name: "确认删除" }));

    expect(await screen.findByText("已删除，但列表刷新失败。")).toBeVisible();
    expect(screen.getByRole("button", { name: "刷新列表" })).toBeEnabled();
    expect(ipcMocks.commitAgentDelete).toHaveBeenCalledTimes(1);
  });

  it("never reuses a failed commit token and requires a new preview", async () => {
    const user = userEvent.setup();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete
      .mockResolvedValueOnce(deleteContract.preview)
      .mockResolvedValueOnce({ ...deleteContract.preview, token: "new-token" });
    ipcMocks.commitAgentDelete
      .mockRejectedValueOnce(
        new IpcError({
          code: "agent.preview_invalid",
          message: "删除预览已失效，请重新检查。",
          operationId: "commit-agent-delete:1",
          fieldErrors: [],
          recovery: { action: "recreatePreview" },
        }),
      )
      .mockResolvedValueOnce(deleteContract.result);

    renderHomePage("codex");
    await user.click(
      await screen.findByRole("button", { name: "删除 code-reviewer" }),
    );
    await user.click(await screen.findByRole("button", { name: "确认删除" }));

    expect(
      await screen.findByRole("button", { name: "重新检查" }),
    ).toBeEnabled();
    expect(
      screen.queryByRole("button", { name: "确认删除" }),
    ).not.toBeInTheDocument();
    expect(ipcMocks.commitAgentDelete).toHaveBeenCalledTimes(1);
    expect(ipcMocks.commitAgentDelete).toHaveBeenLastCalledWith(
      "delete-plan-token",
    );

    await user.click(screen.getByRole("button", { name: "重新检查" }));
    expect(
      await screen.findByRole("button", { name: "确认删除" }),
    ).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "确认删除" }));

    await waitFor(() => {
      expect(ipcMocks.commitAgentDelete).toHaveBeenCalledTimes(2);
    });
    expect(ipcMocks.commitAgentDelete).toHaveBeenLastCalledWith("new-token");
  });

  it("maps an unconfirmed post-delete result to a refresh-only message", async () => {
    const user = userEvent.setup();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete.mockResolvedValue(deleteContract.preview);
    ipcMocks.commitAgentDelete.mockRejectedValue(
      new IpcError({
        code: "agent.verification_failed",
        message: "internal verification details",
        operationId: "commit-agent-delete:verification",
        fieldErrors: [],
        recovery: { action: "refresh" },
      }),
    );

    renderHomePage("codex");
    await user.click(
      await screen.findByRole("button", { name: "删除 code-reviewer" }),
    );
    await user.click(await screen.findByRole("button", { name: "确认删除" }));

    expect(
      await screen.findByText("删除结果未能确认，请刷新列表核实。"),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "刷新列表" })).toBeEnabled();
    expect(
      screen.queryByRole("button", { name: "重新检查" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "在 Finder 中查看备份" }),
    ).not.toBeInTheDocument();
  });

  it("locks Escape and Dialog.Close before the committing view renders", async () => {
    const user = userEvent.setup();
    let resolveCommit!: (value: typeof deleteContract.result) => void;
    let closeWasAttempted = false;
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete.mockResolvedValue(deleteContract.preview);
    ipcMocks.commitAgentDelete.mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveCommit = resolve;
        }),
    );

    renderHomePage("codex");
    await user.click(
      await screen.findByRole("button", { name: "删除 code-reviewer" }),
    );
    const confirmButton = await screen.findByRole("button", {
      name: "确认删除",
    });
    const attemptCloseAfterConfirm = (event: MouseEvent) => {
      if (event.target !== confirmButton) {
        return;
      }
      const closeButton = screen.getByRole("button", {
        name: "关闭删除确认",
      });
      fireEvent.keyDown(closeButton, { key: "Escape" });
      fireEvent.click(closeButton);
      closeWasAttempted = true;
    };
    document.addEventListener("click", attemptCloseAfterConfirm);
    try {
      fireEvent.click(confirmButton);
    } finally {
      document.removeEventListener("click", attemptCloseAfterConfirm);
    }

    expect(closeWasAttempted).toBe(true);
    expect(
      screen.getByRole("dialog", { name: "删除 code-reviewer？" }),
    ).toBeVisible();
    await waitFor(() => {
      expect(ipcMocks.commitAgentDelete).toHaveBeenCalledTimes(1);
    });

    resolveCommit(deleteContract.result);
    expect(await screen.findByText("已删除。")).toBeVisible();
  });

  it("blocks Escape and repeated confirmation while deletion is committing", async () => {
    const user = userEvent.setup();
    let resolveCommit!: (value: typeof deleteContract.result) => void;
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.previewAgentDelete.mockResolvedValue(deleteContract.preview);
    ipcMocks.commitAgentDelete.mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveCommit = resolve;
        }),
    );

    renderHomePage("codex");
    await user.click(
      await screen.findByRole("button", { name: "删除 code-reviewer" }),
    );
    const confirmButton = await screen.findByRole("button", {
      name: "确认删除",
    });
    fireEvent.click(confirmButton);
    fireEvent.click(confirmButton);

    expect(
      await screen.findByRole("button", { name: "正在删除…" }),
    ).toBeDisabled();
    expect(ipcMocks.commitAgentDelete).toHaveBeenCalledTimes(1);
    await user.keyboard("{Escape}");
    expect(
      screen.getByRole("dialog", { name: "删除 code-reviewer？" }),
    ).toBeVisible();
    await user.click(screen.getByTestId("delete-dialog-overlay"));
    expect(
      screen.getByRole("dialog", { name: "删除 code-reviewer？" }),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "取消" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "关闭删除确认" }),
    ).not.toBeInTheDocument();

    resolveCommit(deleteContract.result);
    expect(await screen.findByText("已删除。")).toBeVisible();
  });
  it("imports a source and hands the draft to onImported", async () => {
    const user = userEvent.setup();
    const onImported = vi.fn();
    ipcMocks.scanInstalledAgents.mockResolvedValue(scanWithSources);
    ipcMocks.importAgentForEditing.mockResolvedValue(importResult);

    renderHomePage("codex", onImported);

    await user.click(await screen.findByRole("button", { name: "编辑" }));

    await waitFor(() => {
      expect(onImported).toHaveBeenCalledWith(importResult.draft);
    });
    expect(ipcMocks.importAgentForEditing).toHaveBeenCalledWith(
      "codex-code-reviewer",
      "codex-rev-1",
    );
  });
});
