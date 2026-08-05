import * as PopoverPrimitive from "@radix-ui/react-popover";
import { Check, ChevronDown, FolderGit2 } from "lucide-react";
import { useState } from "react";

import {
  useChooseProjectRoot,
  useClearProjectRoot,
  useProjectContext,
  useSetProjectRoot,
} from "../features/settings/hooks/useProjectContext";
import { cn } from "../lib/formatting/cn";
import { errorMessage } from "../lib/formatting/error";
import { IpcError } from "../lib/ipc/client";

interface ProjectSwitcherProps {
  /** Failures surface through the app-shell toast; cancellation stays silent. */
  onToast: (message: string) => void;
}

const menuItemClass =
  "flex w-full cursor-default items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-sm outline-none transition-colors hover:bg-[var(--surface-hover)] focus-visible:bg-[var(--surface-hover)] disabled:pointer-events-none disabled:opacity-45";

/**
 * Title-bar current-project switcher: the trigger names the current project
 * (directory basename; 「不使用项目」 when none) and opens a menu of recent
 * projects plus the add/clear actions. Switching only mutates app state —
 * the project-context hooks invalidate context, directories, and inventory
 * together, so the home list refreshes on its own.
 *
 * The trigger is an interactive island inside the drag-region title bar; it
 * must never carry (or sit under) data-tauri-drag-region.
 */
export function ProjectSwitcher({ onToast }: ProjectSwitcherProps) {
  const [open, setOpen] = useState(false);
  const context = useProjectContext();
  const chooseProject = useChooseProjectRoot();
  const setProject = useSetProjectRoot();
  const clearProject = useClearProjectRoot();

  const currentRoot = context.data?.currentProjectRoot ?? null;
  const recentRoots = context.data?.recentProjectRoots ?? [];
  // A single in-flight mutation freezes the whole menu so a second action
  // cannot race the first one's invalidation wave.
  const busy = chooseProject.isPending || setProject.isPending ||
    clearProject.isPending;

  const switchTo = async (path: string) => {
    setOpen(false);
    if (path === currentRoot) {
      return;
    }
    try {
      await setProject.mutateAsync(path);
    } catch (caught: unknown) {
      onToast(errorMessage(caught));
    }
  };

  const addProject = async () => {
    setOpen(false);
    try {
      await chooseProject.mutateAsync();
    } catch (caught: unknown) {
      // Closing the native directory picker is a normal outcome, not an error.
      if (isDialogCancelled(caught)) {
        return;
      }
      onToast(errorMessage(caught));
    }
  };

  const clearCurrent = async () => {
    setOpen(false);
    try {
      await clearProject.mutateAsync();
    } catch (caught: unknown) {
      onToast(errorMessage(caught));
    }
  };

  return (
    <PopoverPrimitive.Root onOpenChange={setOpen} open={open}>
      <PopoverPrimitive.Trigger asChild>
        <button
          aria-haspopup="menu"
          className="relative z-[60] inline-flex h-8 items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3.5 text-sm font-medium text-[var(--text)] outline-none transition-colors hover:bg-[var(--surface-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus)]"
          title={currentRoot ?? undefined}
          type="button"
        >
          <span className="sr-only">当前项目：</span>
          <FolderGit2
            aria-hidden="true"
            className="size-4 shrink-0 text-[var(--text-muted)]"
          />
          <span className="max-w-44 truncate">
            {currentRoot === null ? "不使用项目" : directoryName(currentRoot)}
          </span>
          <ChevronDown
            aria-hidden="true"
            className="size-3.5 shrink-0 text-[var(--text-muted)]"
          />
        </button>
      </PopoverPrimitive.Trigger>
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          align="start"
          className="z-50 w-64 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1 text-[var(--text)] shadow-2xl"
          sideOffset={6}
        >
          <div aria-label="切换项目" role="menu">
            {recentRoots.map((path) => {
              const selected = path === currentRoot;
              return (
                <button
                  aria-checked={selected}
                  className={cn(menuItemClass, selected && "font-medium")}
                  disabled={busy}
                  key={path}
                  onClick={() => {
                    void switchTo(path);
                  }}
                  role="menuitemradio"
                  title={path}
                  type="button"
                >
                  <span className="truncate">{directoryName(path)}</span>
                  {selected
                    ? (
                      <Check
                        aria-hidden="true"
                        className="size-3.5 shrink-0 text-[var(--accent)]"
                      />
                    )
                    : null}
                </button>
              );
            })}
            {recentRoots.length > 0
              ? (
                <div
                  className="my-1 h-px bg-[var(--border)]"
                  role="separator"
                />
              )
              : null}
            <button
              className={menuItemClass}
              disabled={busy}
              onClick={() => {
                void addProject();
              }}
              role="menuitem"
              type="button"
            >
              添加项目…
            </button>
            <button
              className={menuItemClass}
              disabled={busy || currentRoot === null}
              onClick={() => {
                void clearCurrent();
              }}
              role="menuitem"
              type="button"
            >
              不使用项目
            </button>
          </div>
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  );
}

/** Projects have no names of their own: display the directory basename, keep the full path in the tooltip. */
function directoryName(path: string): string {
  const segments = path.split("/").filter(Boolean);
  return segments[segments.length - 1] ?? path;
}

function isDialogCancelled(error: unknown): boolean {
  return error instanceof IpcError &&
    error.payload.code === "settings.dialog_cancelled";
}
