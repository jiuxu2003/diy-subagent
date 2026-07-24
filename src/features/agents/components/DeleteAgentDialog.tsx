import { useQueryClient } from "@tanstack/react-query";
import * as Dialog from "@radix-ui/react-dialog";
import { Trash2, X } from "lucide-react";
import { useReducer, useRef } from "react";

import { Button } from "../../../components/ui/Button";
import type { DeleteAgentPreview, DiscoveredAgent } from "../../../contracts";
import { errorMessage } from "../../../lib/formatting/error";
import { platformLabel } from "../../../lib/formatting/platform";
import { IpcError } from "../../../lib/ipc/client";
import { queryKeys } from "../../../lib/query/queryKeys";
import {
  type CommitAgentDeleteOutcome,
  useCommitAgentDelete,
  usePreviewAgentDelete,
  useRevealRecoveryDirectory,
} from "../hooks/useAgents";

type DeleteState =
  | { status: "closed" }
  | { status: "previewing"; source: DiscoveredAgent }
  | {
      status: "ready";
      source: DiscoveredAgent;
      preview: DeleteAgentPreview;
    }
  | {
      status: "committing";
      source: DiscoveredAgent;
      preview: DeleteAgentPreview;
    }
  | {
      status: "failed";
      source: DiscoveredAgent;
      message: string;
      nextAction: "refresh" | "repreview" | "none";
      recoveryId: string | null;
    };

type DeleteAction =
  | { type: "open"; source: DiscoveredAgent }
  | { type: "previewReady"; preview: DeleteAgentPreview }
  | { type: "commit" }
  | {
      type: "fail";
      message: string;
      nextAction: "refresh" | "repreview" | "none";
      recoveryId: string | null;
    }
  | { type: "close" }
  | { type: "complete" };

function deleteReducer(state: DeleteState, action: DeleteAction): DeleteState {
  switch (action.type) {
    case "open":
      return { status: "previewing", source: action.source };
    case "previewReady":
      if (state.status !== "previewing") {
        return state;
      }
      return {
        status: "ready",
        source: state.source,
        preview: action.preview,
      };
    case "commit":
      if (state.status !== "ready") {
        return state;
      }
      return {
        status: "committing",
        source: state.source,
        preview: state.preview,
      };
    case "fail":
      if (state.status === "closed") {
        return state;
      }
      return {
        status: "failed",
        source: state.source,
        message: action.message,
        nextAction: action.nextAction,
        recoveryId: action.recoveryId,
      };
    case "close":
      return state.status === "committing" ? state : { status: "closed" };
    case "complete":
      return { status: "closed" };
  }
}

interface DeleteAgentDialogProps {
  source: DiscoveredAgent;
  onActionError: (message: string) => void;
  onDeleted: (outcome: CommitAgentDeleteOutcome) => void;
}

export function DeleteAgentDialog({
  source,
  onActionError,
  onDeleted,
}: DeleteAgentDialogProps) {
  const [state, dispatch] = useReducer(deleteReducer, { status: "closed" });
  const requestSequence = useRef(0);
  const queryClient = useQueryClient();
  const previewDelete = usePreviewAgentDelete();
  const commitDelete = useCommitAgentDelete();
  const revealRecovery = useRevealRecoveryDirectory();
  const isCommitting = state.status === "committing";
  const open = state.status !== "closed";

  const requestPreview = async () => {
    const requestId = ++requestSequence.current;
    dispatch({ type: "open", source });
    try {
      const preview = await previewDelete.mutateAsync({
        sourceId: source.sourceId,
        expectedRevision: source.revision,
      });
      if (requestId === requestSequence.current) {
        dispatch({ type: "previewReady", preview });
      }
    } catch (error: unknown) {
      if (requestId === requestSequence.current) {
        dispatch(failureAction(error));
      }
    }
  };

  const close = () => {
    if (isCommitting) {
      return;
    }
    requestSequence.current += 1;
    dispatch({ type: "close" });
  };

  const confirmDelete = async () => {
    if (state.status !== "ready") {
      return;
    }
    const token = state.preview.token;
    dispatch({ type: "commit" });
    try {
      const outcome = await commitDelete.mutateAsync(token);
      onDeleted(outcome);
      dispatch({ type: "complete" });
    } catch (error: unknown) {
      dispatch(failureAction(error));
    }
  };

  const refreshInventory = async () => {
    close();
    try {
      await queryClient.invalidateQueries(
        { queryKey: queryKeys.inventory.all, refetchType: "all" },
        { throwOnError: true },
      );
    } catch (error: unknown) {
      onActionError(errorMessage(error));
    }
  };

  const revealBackup = async (recoveryId: string) => {
    try {
      await revealRecovery.mutateAsync(recoveryId);
    } catch (error: unknown) {
      onActionError(errorMessage(error));
    }
  };

  return (
    <Dialog.Root
      onOpenChange={(nextOpen) => {
        if (nextOpen) {
          if (state.status === "closed") {
            void requestPreview();
          }
        } else {
          close();
        }
      }}
      open={open}
    >
      <Dialog.Trigger asChild>
        <Button
          aria-label={`删除 ${source.logicalName}`}
          disabled={state.status === "previewing" || isCommitting}
          size="sm"
          variant="ghost"
        >
          <Trash2 aria-hidden="true" className="size-4" />
          删除
        </Button>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay
          className="fixed inset-0 z-[100] bg-black/35 backdrop-blur-[1px]"
          data-testid="delete-dialog-overlay"
        />
        <Dialog.Content
          className="fixed left-1/2 top-1/2 z-[101] w-[min(32rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-6 shadow-2xl outline-none"
          onEscapeKeyDown={(event) => {
            if (isCommitting) {
              event.preventDefault();
            }
          }}
          onInteractOutside={(event) => {
            if (isCommitting) {
              event.preventDefault();
            }
          }}
          onPointerDownOutside={(event) => {
            if (isCommitting) {
              event.preventDefault();
            }
          }}
        >
          <div className="flex items-start gap-4">
            <div className="min-w-0 flex-1">
              <Dialog.Title className="text-xl font-semibold tracking-tight">
                删除 {source.logicalName}？
              </Dialog.Title>
              <Dialog.Description className="mt-2 text-sm leading-6 text-[var(--text-muted)]">
                删除前会自动创建备份。旧备份会按应用的保留策略清理。
              </Dialog.Description>
            </div>
            {!isCommitting ? (
              <Dialog.Close asChild>
                <Button aria-label="关闭删除确认" size="icon" variant="ghost">
                  <X aria-hidden="true" className="size-4" />
                </Button>
              </Dialog.Close>
            ) : null}
          </div>

          <div aria-live="polite" className="mt-5">
            {state.status === "previewing" ? (
              <p className="text-sm text-[var(--text-muted)]">
                正在检查文件状态和备份条件…
              </p>
            ) : null}
            {state.status === "ready" || state.status === "committing" ? (
              <DeletePreviewFacts
                preview={state.preview}
                source={state.source}
              />
            ) : null}
            {state.status === "failed" ? (
              <div
                className="rounded-xl border border-[var(--danger-border)] bg-[var(--danger-soft)] px-4 py-3 text-sm text-[var(--danger)]"
                role="alert"
              >
                {state.message}
              </div>
            ) : null}
          </div>

          <div className="mt-6 flex flex-wrap justify-end gap-2.5">
            {state.status !== "committing" ? (
              <Dialog.Close asChild>
                <Button variant="secondary">取消</Button>
              </Dialog.Close>
            ) : null}
            {state.status === "ready" ? (
              <Button onClick={() => void confirmDelete()} variant="danger">
                确认删除
              </Button>
            ) : null}
            {state.status === "committing" ? (
              <Button disabled variant="danger">
                正在删除…
              </Button>
            ) : null}
            {state.status === "failed" && state.recoveryId ? (
              <Button
                disabled={revealRecovery.isPending}
                onClick={() => void revealBackup(state.recoveryId ?? "")}
                variant="secondary"
              >
                在 Finder 中查看备份
              </Button>
            ) : null}
            {state.status === "failed" && state.nextAction === "refresh" ? (
              <Button onClick={() => void refreshInventory()}>刷新列表</Button>
            ) : null}
            {state.status === "failed" && state.nextAction === "repreview" ? (
              <Button onClick={() => void requestPreview()}>重新检查</Button>
            ) : null}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function DeletePreviewFacts({
  preview,
  source,
}: {
  preview: DeleteAgentPreview;
  source: DiscoveredAgent;
}) {
  return (
    <div className="divide-y divide-[var(--border)] rounded-xl border border-[var(--border)] bg-[var(--surface-muted)] px-4">
      <DeleteFact label="智能体" value={source.logicalName} />
      <DeleteFact label="来源平台" value={platformLabel(preview.platform)} />
      <DeleteFact label="文件" mono value={preview.targetPathLabel} />
      <div className="py-3 text-sm leading-6 text-[var(--text-muted)]">
        只删除当前平台的这个文件，其他平台的同名智能体不受影响。
      </div>
    </div>
  );
}

function DeleteFact({
  label,
  mono = false,
  value,
}: {
  label: string;
  mono?: boolean;
  value: string;
}) {
  return (
    <div className="grid grid-cols-[5rem_minmax(0,1fr)] gap-3 py-3 text-sm">
      <span className="text-[var(--text-muted)]">{label}</span>
      <span className={mono ? "break-all font-mono" : "break-words"}>
        {value}
      </span>
    </div>
  );
}

function failureAction(error: unknown): DeleteAction {
  if (error instanceof IpcError) {
    const recovery = error.payload.recovery;
    if (recovery?.action === "revealRecoveryDirectory") {
      return {
        type: "fail",
        message: error.payload.message,
        nextAction: "none",
        recoveryId: recovery.recoveryId,
      };
    }
    return {
      type: "fail",
      message: error.payload.message,
      nextAction: recovery?.action === "refresh" ? "refresh" : "repreview",
      recoveryId: null,
    };
  }
  return {
    type: "fail",
    message: errorMessage(error),
    nextAction: "repreview",
    recoveryId: null,
  };
}
