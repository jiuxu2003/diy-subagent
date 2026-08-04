import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { appIpc } from "../../../lib/ipc/client";
import { queryKeys } from "../../../lib/query/queryKeys";

export function useProjectContext() {
  return useQuery({
    queryKey: queryKeys.projectContext,
    queryFn: () => appIpc.getProjectContext(),
  });
}

/**
 * Switching or clearing the current project changes which directories
 * exist, what the inventory contains, and whether pending previews are
 * still valid — refresh all three query families together.
 */
function useProjectInvalidation() {
  const queryClient = useQueryClient();
  return async () => {
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: queryKeys.projectContext }),
      queryClient.invalidateQueries({ queryKey: queryKeys.directories }),
      queryClient.invalidateQueries({ queryKey: queryKeys.inventory.all }),
    ]);
  };
}

export function useChooseProjectRoot() {
  const onSuccess = useProjectInvalidation();
  return useMutation({
    mutationFn: () => appIpc.chooseProjectRoot(),
    onSuccess,
  });
}

export function useSetProjectRoot() {
  const onSuccess = useProjectInvalidation();
  return useMutation({
    mutationFn: (path: string) => appIpc.setProjectRoot(path),
    onSuccess,
  });
}

export function useClearProjectRoot() {
  const onSuccess = useProjectInvalidation();
  return useMutation({
    mutationFn: () => appIpc.clearProjectRoot(),
    onSuccess,
  });
}
