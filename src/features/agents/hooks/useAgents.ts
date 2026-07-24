import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import type {
  AgentDraft,
  AgentPlatform,
  DeleteAgentResult,
  PreviewAgentDeleteRequest,
  TargetSelection,
} from "../../../contracts";
import { appIpc } from "../../../lib/ipc/client";
import { queryKeys } from "../../../lib/query/queryKeys";

export function useInventory(platforms?: AgentPlatform[]) {
  return useQuery({
    queryKey: queryKeys.inventory.platforms(platforms),
    queryFn: () => appIpc.scanInstalledAgents(platforms),
  });
}

export function useImportAgent() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: { sourceId: string; expectedRevision: string }) =>
      appIpc.importAgentForEditing(input.sourceId, input.expectedRevision),
    onSuccess: async () => {
      await queryClient.invalidateQueries({
        queryKey: queryKeys.inventory.all,
      });
    },
  });
}

export function usePreviewAgentInstall() {
  return useMutation({
    mutationFn: (input: { draft: AgentDraft; targets: TargetSelection[] }) =>
      appIpc.previewAgentInstall(input.draft, input.targets),
  });
}

export function useCommitAgentInstall() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (writePlanToken: string) =>
      appIpc.commitAgentInstall(writePlanToken),
    onSuccess: async () => {
      await queryClient.invalidateQueries({
        queryKey: queryKeys.inventory.all,
      });
    },
  });
}

export function usePreviewAgentDelete() {
  return useMutation({
    mutationFn: (request: PreviewAgentDeleteRequest) =>
      appIpc.previewAgentDelete(request),
  });
}

export interface CommitAgentDeleteOutcome {
  result: DeleteAgentResult;
  inventoryRefreshFailed: boolean;
}

export function useCommitAgentDelete() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (
      deletePlanToken: string,
    ): Promise<CommitAgentDeleteOutcome> => {
      const result = await appIpc.commitAgentDelete(deletePlanToken);
      try {
        await queryClient.invalidateQueries(
          { queryKey: queryKeys.inventory.all, refetchType: "all" },
          { throwOnError: true },
        );
        return { result, inventoryRefreshFailed: false };
      } catch {
        return { result, inventoryRefreshFailed: true };
      }
    },
  });
}

export function useRevealRecoveryDirectory() {
  return useMutation({
    mutationFn: (recoveryId: string) =>
      appIpc.revealRecoveryDirectory(recoveryId),
  });
}
