import { ChevronRight, RefreshCw, X } from "lucide-react";
import { useState } from "react";

import type {
  AgentDraft,
  AgentPlatform,
  ConflictAction,
  DirectoryScope,
  PlatformOverride,
  TargetSelection,
} from "../../../contracts";
import { Button } from "../../../components/ui/Button";
import { Combobox } from "../../../components/ui/Combobox";
import {
  FieldShell,
  Input,
  Select,
  Textarea,
} from "../../../components/ui/FormField";
import { HelpTip } from "../../../components/ui/Tooltip";
import { Pill } from "../../../components/ui/Pill";
import { cn } from "../../../lib/formatting/cn";
import { platformLabel } from "../../../lib/formatting/platform";
import { useProjectContext } from "../../settings/hooks/useProjectContext";
import { useCodexModels } from "../hooks/useCodexModels";

interface StructuredEditorProps {
  draft: AgentDraft;
  targets: TargetSelection[];
  isPreviewing: boolean;
  isSavingPersonalTemplate: boolean;
  error: string | null;
  onDraftChange: (draft: AgentDraft) => void;
  onTargetsChange: (targets: TargetSelection[]) => void;
  onPreview: () => void;
  onSavePersonalTemplate: (name: string) => void;
  onBack: () => void;
  personalTemplateSaveMessage: string | null;
}

const platforms: AgentPlatform[] = ["claude", "codex", "cursor"];

type CodexPlatformOverride = Extract<PlatformOverride, { platform: "codex" }>;

/**
 * Radix Select items reject empty-string values, so the "继承" choice
 * round-trips through this sentinel while the stored draft keeps null.
 */
const INHERIT_SENTINEL = "inherit";
const inheritOption = { value: INHERIT_SENTINEL, label: "继承" };

const conflictActionOptions = [
  { value: "fail", label: "冲突时阻止" },
  { value: "replaceAfterBackup", label: "备份后替换" },
];

const claudePermissionModeOptions = [
  inheritOption,
  { value: "plan", label: "plan" },
  { value: "default", label: "default" },
  { value: "acceptEdits", label: "acceptEdits" },
  { value: "dontAsk", label: "dontAsk" },
];

/**
 * Reasoning-effort ladders per GPT model family. Sources: per-family effort
 * support on the official API model pages (developers.openai.com/api/docs/
 * models/*, 2026-08-03: gpt-5.6 supports none..max, gpt-5.5 and gpt-5.4
 * support none..xhigh with none as the 5.4 API default, gpt-5.3-codex
 * supports low..xhigh) plus the ultra tier the gpt-5.6 picker exposes
 * (learn.chatgpt.com/docs/models). Matching uses the longest prefix against
 * the trimmed model id.
 */
const codexEffortLaddersByModelPrefix: readonly (readonly [
  string,
  readonly string[],
])[] = [
  ["gpt-5.6", ["none", "low", "medium", "high", "xhigh", "max", "ultra"]],
  ["gpt-5.5", ["none", "low", "medium", "high", "xhigh"]],
  ["gpt-5.4", ["none", "low", "medium", "high", "xhigh"]],
  ["gpt-5.3", ["low", "medium", "high", "xhigh"]],
];

/**
 * Fallback ladder for unknown/non-GPT models and the inherit (empty) case;
 * mirrors the Codex config-reference baseline (minimal..xhigh), which does
 * not document `none` for `model_reasoning_effort`.
 */
const codexBaselineEffortLadder: readonly string[] = [
  "minimal",
  "low",
  "medium",
  "high",
  "xhigh",
];

/** Prefix table ordered longest-first so overlapping prefixes stay stable. */
const orderedCodexEffortLadders = [...codexEffortLaddersByModelPrefix].sort(
  (a, b) => b[0].length - a[0].length,
);

function codexEffortLadderForModel(
  model: string | null | undefined,
): readonly string[] {
  const normalized = (model ?? "").trim().toLowerCase();
  if (normalized.length === 0) {
    return codexBaselineEffortLadder;
  }
  const match = orderedCodexEffortLadders.find(([prefix]) =>
    normalized.startsWith(prefix)
  );
  return match ? match[1] : codexBaselineEffortLadder;
}

/**
 * Select options for model_reasoning_effort: inherit + the ladder for the
 * chosen model. A stored value outside the ladder stays selectable so user
 * data is never rewritten silently.
 */
function codexEffortOptionsForModel(
  model: string | null | undefined,
  currentEffort: string | null | undefined,
): { value: string; label: string }[] {
  const ladder = codexEffortLadderForModel(model);
  const options = [
    inheritOption,
    ...ladder.map((effort) => ({ value: effort, label: effort })),
  ];
  if (
    currentEffort !== null &&
    currentEffort !== undefined &&
    currentEffort.length > 0 &&
    !ladder.includes(currentEffort)
  ) {
    options.push({ value: currentEffort, label: currentEffort });
  }
  return options;
}

const codexSandboxModeOptions = [
  inheritOption,
  { value: "read-only", label: "read-only" },
  { value: "workspace-write", label: "workspace-write" },
  { value: "danger-full-access", label: "danger-full-access" },
];

const DEVELOPER_INSTRUCTIONS_HELP =
  "写入 developer_instructions 的核心行为指令：定义这个子代理的职责、工作方式与边界。安装前必填。";

const SANDBOX_MODE_HELP =
  "控制子代理的文件系统权限：read-only 只读；workspace-write 可写工作区；danger-full-access 无限制（危险）。继承 = 沿用父会话的沙盒策略。";

function createPlatformOverride(platform: AgentPlatform): PlatformOverride {
  switch (platform) {
    case "claude":
      return {
        platform,
        config: { tools: [], disallowedTools: [], skills: [] },
      };
    case "codex":
      // New codex targets start from the blank-template defaults so both
      // entry paths agree on medium effort plus read-only sandbox.
      return {
        platform,
        config: {
          nicknameCandidates: [],
          modelReasoningEffort: "medium",
          sandboxMode: "read-only",
        },
      };
    case "cursor":
      return { platform, config: {} };
    default: {
      const exhaustive: never = platform;
      return exhaustive;
    }
  }
}

export function StructuredEditor({
  draft,
  targets,
  isPreviewing,
  isSavingPersonalTemplate,
  error,
  onDraftChange,
  onTargetsChange,
  onPreview,
  onSavePersonalTemplate,
  onBack,
  personalTemplateSaveMessage,
}: StructuredEditorProps) {
  const [personalTemplateName, setPersonalTemplateName] = useState(() =>
    draft.logicalName.trim().length > 0
      ? `${draft.logicalName} 模板`
      : "我的模板"
  );

  return (
    <section aria-label="结构化编辑" className="space-y-8">
      {error
        ? (
          <div
            className="rounded-xl border border-[var(--danger-border)] bg-[var(--danger-soft)] px-4 py-3 text-sm font-medium text-[var(--danger)]"
            role="alert"
          >
            {error}
          </div>
        )
        : null}

      <EditorSection
        title="基本信息"
        description="名称决定文件名与调用标识；描述决定何时自动委派。"
      >
        <div className="space-y-5">
          <FieldShell
            htmlFor="logical-name"
            label="名称"
            hint="原生字段 name"
          >
            <Input
              id="logical-name"
              onChange={(event) => {
                onDraftChange({
                  ...draft,
                  logicalName: event.currentTarget.value,
                });
              }}
              spellCheck={false}
              value={draft.logicalName}
            />
          </FieldShell>
          <FieldShell
            htmlFor="description"
            label="描述"
            hint="说明何时使用，也说明何时不要使用"
          >
            <Textarea
              className="min-h-14 transition-[min-height] duration-200 focus:min-h-28"
              id="description"
              onChange={(event) => {
                onDraftChange({
                  ...draft,
                  description: event.currentTarget.value,
                });
              }}
              value={draft.description}
            />
          </FieldShell>
          <FieldShell
            htmlFor="developer-instructions"
            label="遵循指令"
            labelAccessory={
              <HelpTip
                aria-label="遵循指令说明"
                content={DEVELOPER_INSTRUCTIONS_HELP}
              />
            }
            hint="原生字段 developer_instructions"
          >
            <Textarea
              className="min-h-24 transition-[min-height] duration-200 focus:min-h-64"
              id="developer-instructions"
              onChange={(event) => {
                onDraftChange({
                  ...draft,
                  developerInstructions: event.currentTarget.value,
                });
              }}
              value={draft.developerInstructions}
            />
          </FieldShell>
        </div>
      </EditorSection>

      <EditorSection title="目标平台与高级字段">
        <div className="divide-y divide-[var(--border)] rounded-xl border border-[var(--border)] bg-[var(--surface)]">
          {platforms.map((platform) => (
            <PlatformTarget
              draft={draft}
              key={platform}
              onDraftChange={onDraftChange}
              onTargetsChange={onTargetsChange}
              platform={platform}
              targets={targets}
            />
          ))}
        </div>
      </EditorSection>

      <EditorSection
        title="保存为个人模板"
        description="模板保存在本机，可重复使用。"
      >
        <div className="grid grid-cols-[minmax(0,1fr)_auto] items-end gap-5">
          <FieldShell htmlFor="personal-template-name" label="模板名称">
            <Input
              id="personal-template-name"
              onChange={(event) => {
                setPersonalTemplateName(event.currentTarget.value);
              }}
              value={personalTemplateName}
            />
          </FieldShell>
          <Button
            disabled={isSavingPersonalTemplate ||
              personalTemplateName.trim().length === 0}
            onClick={() => {
              onSavePersonalTemplate(personalTemplateName.trim());
            }}
            variant="secondary"
          >
            {isSavingPersonalTemplate ? "正在保存…" : "保存个人模板"}
          </Button>
        </div>
        {personalTemplateSaveMessage
          ? (
            <p className="mt-3 text-sm text-[var(--text-muted)]" role="status">
              {personalTemplateSaveMessage}
            </p>
          )
          : null}
      </EditorSection>

      {/* Plain in-flow action row at the end of the form: a sticky footer
          kept covering the last sections while scrolling. */}
      <footer className="flex items-center justify-between gap-4 border-t border-[var(--border)] pt-5">
        <p className="text-sm text-[var(--text-muted)]">
          已选 {targets.length} 个平台
        </p>
        <div className="flex items-center gap-2.5">
          <Button onClick={onBack} size="lg" variant="ghost">
            取消
          </Button>
          <Button
            disabled={isPreviewing || targets.length === 0}
            onClick={onPreview}
            size="lg"
          >
            {isPreviewing ? "正在生成预览…" : "生成预览"}
          </Button>
        </div>
      </footer>
    </section>
  );
}

function EditorSection({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: React.ReactNode;
}) {
  return (
    <section className="space-y-5">
      <div className="border-b border-[var(--border)] pb-2.5">
        <h2 className="text-base font-semibold">{title}</h2>
        {description
          ? (
            <p className="mt-1 text-sm text-[var(--text-muted)]">
              {description}
            </p>
          )
          : null}
      </div>
      {children}
    </section>
  );
}

function PlatformTarget({
  platform,
  draft,
  targets,
  onDraftChange,
  onTargetsChange,
}: {
  platform: AgentPlatform;
  draft: AgentDraft;
  targets: TargetSelection[];
  onDraftChange: (draft: AgentDraft) => void;
  onTargetsChange: (targets: TargetSelection[]) => void;
}) {
  const selected = targets.find((target) => target.platform === platform);
  const platformOverride = draft.platformOverrides[platform] ??
    createPlatformOverride(platform);
  const importedPlatform = draft.provenance.kind === "imported"
    ? Object.keys(draft.platformOverrides)[0]
    : undefined;
  const disabled = draft.provenance.kind === "imported" &&
    importedPlatform !== platform;

  const toggle = () => {
    if (selected) {
      onTargetsChange(targets.filter((target) => target.platform !== platform));
      return;
    }
    if (draft.platformOverrides[platform] === undefined) {
      onDraftChange({
        ...draft,
        platformOverrides: {
          ...draft.platformOverrides,
          [platform]: platformOverride,
        },
      });
    }
    onTargetsChange([
      ...targets,
      { platform, scope: "personal", conflictAction: "fail" },
    ]);
  };

  return (
    <div className="px-4 py-3">
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-2.5">
          {/* The imported-only note stays outside the label so it never
              pollutes the checkbox accessible name. */}
          <label className="flex items-center gap-2.5 text-sm font-medium">
            <input
              checked={Boolean(selected)}
              className="size-4 accent-[var(--accent)]"
              disabled={disabled}
              onChange={toggle}
              type="checkbox"
            />
            {platformLabel(platform)}
          </label>
          {disabled
            ? (
              <span className="text-xs text-[var(--text-muted)]">
                仅可写回来源平台
              </span>
            )
            : null}
        </div>
        {selected
          ? (
            <div className="flex items-center gap-2">
              {platform === "codex"
                ? (
                  <CodexScopeSelect
                    onValueChange={(next) => {
                      onTargetsChange(
                        targets.map((target) =>
                          target.platform === platform
                            ? { ...target, scope: next }
                            : target
                        ),
                      );
                    }}
                    value={selected.scope}
                  />
                )
                : null}
              <Select
                aria-label={`${platformLabel(platform)} 冲突策略`}
                className="w-44"
                onValueChange={(next) => {
                  onTargetsChange(
                    targets.map((target) =>
                      target.platform === platform
                        ? { ...target, conflictAction: next as ConflictAction }
                        : target
                    ),
                  );
                }}
                options={conflictActionOptions}
                value={selected.conflictAction}
              />
            </div>
          )
          : null}
      </div>
      {selected
        ? (
          <PlatformAdvancedFields
            draft={draft}
            onChange={onDraftChange}
            platform={platform}
            value={platformOverride}
          />
        )
        : null}
    </div>
  );
}

/**
 * Install-location choice for Codex: the personal `~/.codex/agents` root or
 * the current project's `.codex/agents`. The project option only appears
 * once a current project is selected in settings; a stale `project` value
 * (project cleared while editing) stays selectable so the preview can
 * surface the actionable backend error instead of silently rewriting the
 * selection.
 */
function CodexScopeSelect({
  value,
  onValueChange,
}: {
  value: DirectoryScope;
  onValueChange: (next: DirectoryScope) => void;
}) {
  const context = useProjectContext();
  const hasProject = Boolean(context.data?.currentProjectRoot);
  const options = [{ value: "personal", label: "安装到 global 目录" }];
  if (hasProject || value === "project") {
    options.push({ value: "project", label: "安装到当前项目" });
  }
  return (
    <Select
      aria-label="Codex 安装位置"
      className="w-44"
      onValueChange={(next) => {
        onValueChange(next as DirectoryScope);
      }}
      options={options}
      value={value}
    />
  );
}

function PlatformAdvancedFields({
  platform,
  value,
  draft,
  onChange,
}: {
  platform: AgentPlatform;
  value: PlatformOverride;
  draft: AgentDraft;
  onChange: (draft: AgentDraft) => void;
}) {
  const update = (next: PlatformOverride) => {
    onChange({
      ...draft,
      platformOverrides: { ...draft.platformOverrides, [platform]: next },
    });
  };

  if (value.platform === "claude") {
    return (
      <div className="mt-3 grid grid-cols-3 gap-5 border-t border-[var(--border)] pt-3">
        <FieldShell htmlFor="claude-model" label="model">
          <Input
            id="claude-model"
            onChange={(event) => {
              update({
                ...value,
                config: {
                  ...value.config,
                  model: nullable(event.currentTarget.value),
                },
              });
            }}
            placeholder="inherit"
            value={value.config.model ?? ""}
          />
        </FieldShell>
        <FieldShell htmlFor="claude-permission" label="permissionMode">
          <Select
            id="claude-permission"
            onValueChange={(next) => {
              update({
                ...value,
                config: {
                  ...value.config,
                  permissionMode: fromSelectValue(next),
                },
              });
            }}
            options={claudePermissionModeOptions}
            value={toSelectValue(value.config.permissionMode)}
          />
        </FieldShell>
        <FieldShell htmlFor="claude-tools" label="tools" hint="逗号分隔">
          <Input
            id="claude-tools"
            onChange={(event) => {
              update({
                ...value,
                config: {
                  ...value.config,
                  tools: commaItems(event.currentTarget.value),
                },
              });
            }}
            value={value.config.tools.join(", ")}
          />
        </FieldShell>
      </div>
    );
  }
  if (value.platform === "codex") {
    return <CodexAdvancedFields onUpdate={update} value={value} />;
  }
  return (
    <div className="mt-3 grid grid-cols-3 gap-5 border-t border-[var(--border)] pt-3">
      <FieldShell htmlFor="cursor-model" label="model">
        <Input
          id="cursor-model"
          onChange={(event) => {
            update({
              ...value,
              config: {
                ...value.config,
                model: nullable(event.currentTarget.value),
              },
            });
          }}
          placeholder="inherit"
          value={value.config.model ?? ""}
        />
      </FieldShell>
      <label className="flex items-center gap-2.5 self-end rounded-lg border border-[var(--border)] px-3 py-1.5 text-sm font-medium">
        <input
          checked={value.config.readonly ?? false}
          className="size-4 accent-[var(--accent)]"
          onChange={(event) => {
            update({
              ...value,
              config: {
                ...value.config,
                readonly: event.currentTarget.checked,
              },
            });
          }}
          type="checkbox"
        />
        readonly
      </label>
      <label className="flex items-center gap-2.5 self-end rounded-lg border border-[var(--border)] px-3 py-1.5 text-sm font-medium">
        <input
          checked={value.config.isBackground ?? false}
          className="size-4 accent-[var(--accent)]"
          onChange={(event) => {
            update({
              ...value,
              config: {
                ...value.config,
                isBackground: event.currentTarget.checked,
              },
            });
          }}
          type="checkbox"
        />
        is_background
      </label>
    </div>
  );
}

/**
 * Codex advanced row. Lives in its own component so the model catalog is
 * only fetched once the Codex target is actually selected.
 */
function CodexAdvancedFields({
  value,
  onUpdate,
}: {
  value: CodexPlatformOverride;
  onUpdate: (next: PlatformOverride) => void;
}) {
  const models = useCodexModels();
  const catalogModels = models.catalog?.models ?? [];
  const hasExtraConfig = (value.config.extraToml ?? "").trim().length > 0;
  const [nicknameInput, setNicknameInput] = useState("");
  // Auto-open when the draft arrives with extra config (imported files and
  // the MCP/skills templates) so the preserved content is visible up front.
  const [advancedOpen, setAdvancedOpen] = useState(hasExtraConfig);
  const effortOptions = codexEffortOptionsForModel(
    value.config.model,
    value.config.modelReasoningEffort,
  );
  const nicknames = value.config.nicknameCandidates;

  const setNicknames = (next: string[]) => {
    onUpdate({
      ...value,
      config: { ...value.config, nicknameCandidates: next },
    });
  };
  const commitNicknameInput = () => {
    const nickname = nicknameInput.trim();
    if (nickname.length === 0) {
      return;
    }
    setNicknameInput("");
    if (nicknames.includes(nickname)) {
      return;
    }
    setNicknames([...nicknames, nickname]);
  };

  return (
    <div className="mt-3 grid grid-cols-3 gap-5 border-t border-[var(--border)] pt-3">
      <FieldShell
        htmlFor="codex-model"
        label="模型"
        hint={modelCatalogHint(models)}
      >
        <div className="flex items-center gap-2">
          <Combobox
            className="min-w-0 flex-1"
            emptyState={<ModelPanelEmptyState models={models} />}
            id="codex-model"
            noMatchState={
              <p className="px-3 py-2 text-sm text-[var(--text-muted)]">
                没有匹配的模型，可手动输入
              </p>
            }
            onValueChange={(next) => {
              onUpdate({
                ...value,
                config: { ...value.config, model: nullable(next) },
              });
            }}
            options={catalogModels}
            placeholder="继承父会话"
            spellCheck={false}
            triggerLabel="选择模型"
            value={value.config.model ?? ""}
          />
          <Button
            aria-label="刷新模型列表"
            className="shrink-0"
            disabled={models.isFetching}
            onClick={() => {
              models.refresh();
            }}
            size="icon"
            variant="secondary"
          >
            <RefreshCw
              aria-hidden="true"
              className={cn("size-3.5", models.isFetching && "animate-spin")}
            />
          </Button>
        </div>
      </FieldShell>
      <FieldShell
        htmlFor="codex-effort"
        label="思考强度"
        hint="档位随模型而定"
      >
        <Select
          id="codex-effort"
          onValueChange={(next) => {
            onUpdate({
              ...value,
              config: {
                ...value.config,
                modelReasoningEffort: fromSelectValue(next),
              },
            });
          }}
          options={effortOptions}
          value={toSelectValue(value.config.modelReasoningEffort)}
        />
      </FieldShell>
      <FieldShell
        htmlFor="codex-sandbox"
        label="沙盒模式"
        labelAccessory={
          <HelpTip aria-label="沙盒模式说明" content={SANDBOX_MODE_HELP} />
        }
      >
        <Select
          id="codex-sandbox"
          onValueChange={(next) => {
            onUpdate({
              ...value,
              config: {
                ...value.config,
                sandboxMode: fromSelectValue(next),
              },
            });
          }}
          options={codexSandboxModeOptions}
          value={toSelectValue(value.config.sandboxMode)}
        />
      </FieldShell>
      <div className="col-span-3">
        <FieldShell
          htmlFor="codex-nicknames"
          label="显示昵称"
          hint="回车添加；仅限 ASCII 字母、数字、空格、- 与 _"
        >
          <div className="flex flex-wrap items-center gap-1.5">
            {nicknames.map((nickname) => (
              <Pill className="pr-1" key={nickname}>
                {nickname}
                <button
                  aria-label={`移除昵称 ${nickname}`}
                  className="rounded-full p-0.5 transition-colors hover:text-[var(--text)]"
                  onClick={() => {
                    setNicknames(
                      nicknames.filter((item) => item !== nickname),
                    );
                  }}
                  type="button"
                >
                  <X aria-hidden="true" className="size-3" />
                </button>
              </Pill>
            ))}
            <Input
              className="min-w-44 flex-1"
              id="codex-nicknames"
              onChange={(event) => {
                setNicknameInput(event.currentTarget.value);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  commitNicknameInput();
                }
              }}
              placeholder="运行多个实例时用于区分显示"
              spellCheck={false}
              value={nicknameInput}
            />
          </div>
        </FieldShell>
      </div>
      <div className="col-span-3">
        <button
          aria-expanded={advancedOpen}
          className="flex items-center gap-1 text-sm font-medium text-[var(--text-muted)] transition-colors hover:text-[var(--text)]"
          onClick={() => {
            setAdvancedOpen((open) => !open);
          }}
          type="button"
        >
          <ChevronRight
            aria-hidden="true"
            className={cn(
              "size-3.5 transition-transform",
              advancedOpen && "rotate-90",
            )}
          />
          高级配置（TOML）
        </button>
        {advancedOpen
          ? (
            <div className="mt-2.5 space-y-1.5">
              <Textarea
                aria-label="高级配置（TOML）"
                className="font-mono text-xs leading-5"
                id="codex-extra-toml"
                onChange={(event) => {
                  const text = event.currentTarget.value;
                  onUpdate({
                    ...value,
                    config: {
                      ...value.config,
                      extraToml: text.trim().length === 0 ? null : text,
                    },
                  });
                }}
                rows={6}
                spellCheck={false}
                value={value.config.extraToml ?? ""}
              />
              <p className="text-xs text-[var(--text-subtle)]">
                可写官方支持的其他 config.toml 键（如 [mcp_servers.*]、[[skills.config]]），安装与另存模板时原样写入；名称、描述、模型等基础字段不可在此覆盖。
              </p>
            </div>
          )
          : null}
      </div>
    </div>
  );
}

/** Panel body when the catalog holds no models at all. */
function ModelPanelEmptyState({
  models,
}: {
  models: ReturnType<typeof useCodexModels>;
}) {
  if (models.isError) {
    return (
      <div className="space-y-2 px-3 py-2">
        <p className="text-sm text-[var(--text-muted)]">
          获取模型列表失败，可手动输入
        </p>
        <Button
          disabled={models.isFetching}
          onClick={() => {
            models.refresh();
          }}
          size="sm"
          variant="secondary"
        >
          重试
        </Button>
      </div>
    );
  }
  return (
    <p className="px-3 py-2 text-sm text-[var(--text-muted)]">
      未获取到模型列表，可手动输入
    </p>
  );
}

/** Status line under the model input; failures downgrade to manual entry. */
function modelCatalogHint(models: ReturnType<typeof useCodexModels>): string {
  if (models.isFetching) {
    return "正在获取模型列表…";
  }
  if (models.isError) {
    return "获取模型列表失败，可手动输入";
  }
  if (models.catalog === null) {
    return "可手动输入";
  }
  if (models.catalog.models.length === 0) {
    return "模型列表为空，可手动输入";
  }
  if (models.catalog.fromCache) {
    return "列表来自缓存，可手动输入";
  }
  return `已获取 ${String(models.catalog.models.length)} 个模型`;
}

function commaItems(value: string): string[] {
  return value
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean);
}

function nullable(value: string): string | null {
  const normalized = value.trim();
  return normalized.length === 0 ? null : normalized;
}

/** Maps a stored nullable field to the Select value (null → inherit sentinel). */
function toSelectValue(value: string | null | undefined): string {
  return value ?? INHERIT_SENTINEL;
}

/** Maps a Select value back to the stored field (inherit sentinel → null). */
function fromSelectValue(value: string): string | null {
  return value === INHERIT_SENTINEL ? null : value;
}
