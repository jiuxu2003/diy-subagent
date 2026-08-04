import { ArrowLeft, Folder, FolderGit2 } from "lucide-react";
import { useState } from "react";

import type { AgentPlatform, PlatformDirectory } from "../../../contracts";
import { Button } from "../../../components/ui/Button";
import { Pill } from "../../../components/ui/Pill";
import { errorMessage } from "../../../lib/formatting/error";
import { platformLabel } from "../../../lib/formatting/platform";
import {
  useChoosePlatformDirectory,
  usePlatformDirectories,
  useResetPlatformDirectory,
} from "../hooks/usePlatformDirectories";
import {
  useChooseProjectRoot,
  useClearProjectRoot,
  useProjectContext,
  useSetProjectRoot,
} from "../hooks/useProjectContext";

interface SettingsPageProps {
  onBack: () => void;
}

/**
 * Settings sub-page in the CC-Switch add-page shape: a back-arrow header
 * above card-style rows for the current project and platform directories.
 */
export function SettingsPage({ onBack }: SettingsPageProps) {
  const directories = usePlatformDirectories();
  const choose = useChoosePlatformDirectory();
  const reset = useResetPlatformDirectory();
  const [error, setError] = useState<string | null>(null);

  const chooseDirectory = async (platform: AgentPlatform) => {
    setError(null);
    try {
      await choose.mutateAsync(platform);
    } catch (caught: unknown) {
      const message = errorMessage(caught);
      if (!message.includes("未选择目录")) {
        setError(message);
      }
    }
  };
  const resetDirectory = async (platform: AgentPlatform) => {
    setError(null);
    try {
      await reset.mutateAsync(platform);
    } catch (caught: unknown) {
      setError(errorMessage(caught));
    }
  };

  return (
    <section
      aria-labelledby="settings-heading"
      className="mx-auto w-full max-w-4xl"
    >
      <header className="flex items-center gap-3.5 border-b border-[var(--border)] pb-4">
        <Button
          aria-label="返回"
          className="size-9 rounded-xl"
          onClick={onBack}
          size="icon"
          variant="secondary"
        >
          <ArrowLeft className="size-4" aria-hidden="true" />
        </Button>
        <h1
          id="settings-heading"
          className="text-2xl font-semibold tracking-tight"
        >
          设置
        </h1>
      </header>

      <div className="space-y-5 pt-6">
        {error
          ? (
            <div
              className="rounded-xl border border-[var(--danger-border)] bg-[var(--danger-soft)] px-4 py-3 text-sm text-[var(--danger)]"
              role="alert"
            >
              {error}
            </div>
          )
          : null}

        <CurrentProjectCard onError={setError} />

        <p className="text-sm text-[var(--text-muted)]">
          subagent 安装到以下目录，个人目录可为每个平台自定义。
        </p>

        {directories.isPending
          ? <p className="text-sm text-[var(--text-muted)]">正在解析平台目录…</p>
          : null}
        {directories.error
          ? (
            <p className="text-sm text-[var(--danger)]">
              {errorMessage(directories.error)}
            </p>
          )
          : null}

        {directories.data
          ? (
            <ul className="space-y-5">
              {directories.data.map((directory) => (
                <li
                  className="flex items-center gap-4 rounded-2xl border border-[var(--border)] bg-[var(--surface)] px-5 py-4 shadow-[var(--shadow-card)] transition-shadow hover:shadow-[var(--shadow-card-hover)]"
                  key={`${directory.platform}:${directory.scope}`}
                >
                  {/* Decorative directory tile; the platform name next to it
                      is the real label. */}
                  <span
                    aria-hidden="true"
                    className="flex size-12 shrink-0 items-center justify-center rounded-[14px] border border-[var(--border)] bg-[var(--surface)] text-[var(--text-muted)]"
                  >
                    <Folder className="size-5" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                      <h2 className="text-lg font-semibold">
                        {platformLabel(directory.platform)}
                      </h2>
                      <Pill tone="neutral">
                        {directory.scope === "project" ? "项目" : "个人"}
                      </Pill>
                      <Pill
                        tone={directory.availability === "ready"
                          ? "success"
                          : directory.availability === "missing"
                          ? "warning"
                          : "danger"}
                      >
                        {availabilityLabel(directory)}
                      </Pill>
                      {directory.source === "userOverride"
                        ? <Pill tone="neutral">自定义</Pill>
                        : null}
                    </div>
                    <p className="mt-1 break-all font-mono text-xs text-[var(--text-muted)]">
                      {directory.absolutePath}
                    </p>
                    <p className="mt-1 text-xs text-[var(--text-subtle)]">
                      可读：{directory.canRead ? "是" : "否"}{" "}
                      · 可写：{directory.canWrite ? "是" : "未确认"}
                    </p>
                  </div>
                  {/* Project directories derive from the current project and
                      cannot be pointed elsewhere. */}
                  {directory.scope === "personal"
                    ? (
                      <div className="flex shrink-0 gap-2">
                        <Button
                          disabled={choose.isPending}
                          onClick={() =>
                            void chooseDirectory(directory.platform)}
                          size="sm"
                          variant="secondary"
                        >
                          选择目录
                        </Button>
                        <Button
                          disabled={directory.source === "default" ||
                            reset.isPending}
                          onClick={() => void resetDirectory(directory.platform)}
                          size="sm"
                          variant="ghost"
                        >
                          恢复默认
                        </Button>
                      </div>
                    )
                    : null}
                </li>
              ))}
            </ul>
          )
          : null}

        <p className="text-xs text-[var(--text-muted)]">
          缺失的目录会在安装时自动创建。
        </p>
      </div>
    </section>
  );
}

function CurrentProjectCard({
  onError,
}: {
  onError: (message: string | null) => void;
}) {
  const context = useProjectContext();
  const chooseProject = useChooseProjectRoot();
  const setProject = useSetProjectRoot();
  const clearProject = useClearProjectRoot();
  const busy = chooseProject.isPending || setProject.isPending ||
    clearProject.isPending;

  const pickProject = async () => {
    onError(null);
    try {
      await chooseProject.mutateAsync();
    } catch (caught: unknown) {
      const message = errorMessage(caught);
      if (!message.includes("未选择目录")) {
        onError(message);
      }
    }
  };
  const switchProject = async (path: string) => {
    onError(null);
    try {
      await setProject.mutateAsync(path);
    } catch (caught: unknown) {
      onError(errorMessage(caught));
    }
  };
  const removeProject = async () => {
    onError(null);
    try {
      await clearProject.mutateAsync();
    } catch (caught: unknown) {
      onError(errorMessage(caught));
    }
  };

  const current = context.data?.currentProjectRoot ?? null;
  const recents = (context.data?.recentProjectRoots ?? []).filter(
    (path) => path !== current,
  );

  return (
    <section
      aria-label="当前项目"
      className="flex items-start gap-4 rounded-2xl border border-[var(--border)] bg-[var(--surface)] px-5 py-4 shadow-[var(--shadow-card)] transition-shadow hover:shadow-[var(--shadow-card-hover)]"
    >
      <span
        aria-hidden="true"
        className="flex size-12 shrink-0 items-center justify-center rounded-[14px] border border-[var(--border)] bg-[var(--surface)] text-[var(--text-muted)]"
      >
        <FolderGit2 className="size-5" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
          <h2 className="text-lg font-semibold">当前项目</h2>
          {current === null
            ? <Pill tone="warning">未选择</Pill>
            : <Pill tone="success">已选择</Pill>}
        </div>
        {current !== null
          ? (
            <p className="mt-1 break-all font-mono text-xs text-[var(--text-muted)]">
              {current}
            </p>
          )
          : null}
        <p className="mt-1 text-xs text-[var(--text-subtle)]">
          选择项目后可把 subagent 安装到项目内，随代码仓库共享。
        </p>
        {recents.length > 0
          ? (
            <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
              <span className="text-xs text-[var(--text-muted)]">最近：</span>
              {recents.map((path) => (
                <button
                  className="max-w-64 truncate rounded-full border border-[var(--border)] px-2.5 py-0.5 font-mono text-xs text-[var(--text-muted)] transition-colors hover:text-[var(--text)] disabled:opacity-50"
                  disabled={busy}
                  key={path}
                  onClick={() => void switchProject(path)}
                  title={path}
                  type="button"
                >
                  {projectDisplayName(path)}
                </button>
              ))}
            </div>
          )
          : null}
      </div>
      <div className="flex shrink-0 gap-2">
        <Button
          disabled={busy}
          onClick={() => void pickProject()}
          size="sm"
          variant="secondary"
        >
          {current === null ? "选择项目" : "更换项目"}
        </Button>
        <Button
          disabled={current === null || busy}
          onClick={() => void removeProject()}
          size="sm"
          variant="ghost"
        >
          清除
        </Button>
      </div>
    </section>
  );
}

/** Recent-project pills show the directory name; the full path stays in the tooltip. */
function projectDisplayName(path: string): string {
  const segments = path.split("/").filter(Boolean);
  return segments[segments.length - 1] ?? path;
}

function availabilityLabel(directory: PlatformDirectory): string {
  switch (directory.availability) {
    case "ready":
      return "可用";
    case "missing":
      // Distinguish "platform installed but agents dir not created yet"
      // from "platform itself not detected" to avoid looking like a bug.
      // Missing project directories are always the former: they are
      // created on install.
      return directory.scope === "project" || directory.platformDetected
        ? "agents 目录未创建（安装时自动创建）"
        : "未检测到该平台";
    case "permissionDenied":
      return "无权限";
    case "invalidOverride":
      return "路径无效";
    default:
      return directory.availability;
  }
}
