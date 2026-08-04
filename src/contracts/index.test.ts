import { describe, expect, it } from "vitest";

import deleteAgentContractFixture from "../../tests/fixtures/delete-agent-contract.json?raw";
import importAgentResultFixture from "../../tests/fixtures/import-agent-result-claude.json?raw";
import platformDirectoryFixture from "../../tests/fixtures/platform-directory-claude.json?raw";
import previewBatchFixture from "../../tests/fixtures/preview-batch-codex.json?raw";
import projectContextFixture from "../../tests/fixtures/project-context.json?raw";
import {
  codexModelListSchema,
  deleteAgentContractFixtureSchema,
  importAgentResultSchema,
  platformDirectorySchema,
  previewBatchSchema,
  projectContextSchema,
  targetSelectionSchema,
} from "./index";

const importedFixtures = [
  {
    platform: "claude",
    platformOverrides: {
      claude: {
        platform: "claude",
        config: { tools: [], disallowedTools: [], skills: [] },
      },
    },
  },
  {
    platform: "codex",
    platformOverrides: {
      codex: {
        platform: "codex",
        config: { nicknameCandidates: [] },
      },
    },
  },
  {
    platform: "cursor",
    platformOverrides: {
      cursor: { platform: "cursor", config: {} },
    },
  },
] as const;

describe("importAgentResultSchema", () => {
  it("accepts the shared Rust import DTO fixture", () => {
    const fixture: unknown = JSON.parse(importAgentResultFixture);

    const parsed = importAgentResultSchema.parse(fixture);

    expect(parsed.draft.developerInstructions).toContain(
      "Inspect the requested work.",
    );
    expect(parsed.draft.provenance).toEqual({
      kind: "imported",
      sourceId: "source-id",
      expectedRevision: "revision",
    });
    expect(Object.keys(parsed.draft.platformOverrides)).toEqual(["claude"]);
  });

  for (const fixture of importedFixtures) {
    it(`accepts a ${fixture.platform} import with only its native override`, () => {
      const parsed = importAgentResultSchema.safeParse({
        draft: {
          logicalName: "imported-agent",
          description: "Imported native agent.",
          developerInstructions: "Inspect the requested work.",
          platformOverrides: fixture.platformOverrides,
          provenance: {
            kind: "imported",
            sourceId: "source-id",
            expectedRevision: "revision",
          },
        },
        platform: fixture.platform,
        sourceId: "source-id",
        sourceRevision: "revision",
        adapterContractVersion: "1.0.0",
        preservedFields: [],
      });

      expect(parsed.success).toBe(true);
      if (parsed.success) {
        expect(Object.keys(parsed.data.draft.platformOverrides)).toEqual([
          fixture.platform,
        ]);
      }
    });
  }
});

describe("deleteAgentContractFixtureSchema", () => {
  it("accepts the shared Rust delete DTO fixture", () => {
    const fixture: unknown = JSON.parse(deleteAgentContractFixture);

    const parsed = deleteAgentContractFixtureSchema.parse(fixture);

    expect(parsed.previewRequest).toEqual({
      sourceId: "src_0123456789abcdef01234567",
      expectedRevision: "revision-1",
    });
    expect(parsed.commitRequest).toEqual({
      deletePlanToken: "delete-plan-token",
    });
    expect(parsed.preview.targetPathLabel).toBe(
      "~/.codex/agents/code_mapper.toml",
    );
		expect(parsed.preview.currentRevision).toBe("revision-1");
		expect(parsed.result).toEqual({
			operationId: "01234567-89ab-4cde-8fab-0123456789ab",
			sourceId: "src_0123456789abcdef01234567",
			platform: "codex",
			targetPathLabel: "~/.codex/agents/code_mapper.toml",
		});
  });
});

describe("codexModelListSchema", () => {
  it("accepts a model catalog payload", () => {
    const parsed = codexModelListSchema.parse({
      baseUrl: "https://api.openai.com/v1",
      models: ["gpt-5.4", "gpt-5.6-sol"],
      fetchedAtMs: 1_753_000_000_000,
      fromCache: true,
    });

    expect(parsed.models).toEqual(["gpt-5.4", "gpt-5.6-sol"]);
    expect(parsed.fromCache).toBe(true);
  });

  it("rejects a payload without a models array", () => {
    const parsed = codexModelListSchema.safeParse({
      baseUrl: "https://api.openai.com/v1",
      fetchedAtMs: 0,
      fromCache: false,
    });

    expect(parsed.success).toBe(false);
  });
});

describe("previewBatchSchema", () => {
  it("accepts the shared Rust preview batch fixture with draft warnings", () => {
    const fixture: unknown = JSON.parse(previewBatchFixture);

    const parsed = previewBatchSchema.parse(fixture);

    expect(parsed.draftIssues).toHaveLength(1);
    expect(parsed.draftIssues[0]?.code).toBe("agent.codex_builtin_shadowed");
    expect(parsed.draftIssues[0]?.severity).toBe("warning");
    expect(parsed.targets[0]?.platform).toBe("codex");
  });
});

describe("platformDirectorySchema", () => {
  it("accepts the shared Rust platform directory fixture", () => {
    const fixture: unknown = JSON.parse(platformDirectoryFixture);

    const parsed = platformDirectorySchema.parse(fixture);

    expect(parsed.availability).toBe("missing");
    expect(parsed.platformDetected).toBe(true);
    expect(parsed.scope).toBe("personal");
  });

  it("accepts a Codex project-scope directory", () => {
    const parsed = platformDirectorySchema.parse({
      platform: "codex",
      scope: "project",
      absolutePath: "/Users/example/workspace/demo-project/.codex/agents",
      source: "project",
      availability: "missing",
      platformDetected: false,
      canRead: false,
      canWrite: false,
    });

    expect(parsed.scope).toBe("project");
    expect(parsed.source).toBe("project");
  });
});

describe("projectContextSchema", () => {
  it("accepts the shared Rust project context fixture", () => {
    const fixture: unknown = JSON.parse(projectContextFixture);

    const parsed = projectContextSchema.parse(fixture);

    expect(parsed.currentProjectRoot).toBe(
      "/Users/example/workspace/demo-project",
    );
    expect(parsed.recentProjectRoots).toHaveLength(2);
  });

  it("accepts an empty project context", () => {
    const parsed = projectContextSchema.parse({
      currentProjectRoot: null,
      recentProjectRoots: [],
    });

    expect(parsed.currentProjectRoot).toBeNull();
  });
});

describe("targetSelectionSchema", () => {
  it("requires an explicit scope on install targets", () => {
    expect(
      targetSelectionSchema.safeParse({
        platform: "codex",
        scope: "project",
        conflictAction: "fail",
      }).success,
    ).toBe(true);
    expect(
      targetSelectionSchema.safeParse({
        platform: "codex",
        conflictAction: "fail",
      }).success,
    ).toBe(false);
  });
});
