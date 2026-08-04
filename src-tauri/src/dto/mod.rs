use serde::{Deserialize, Serialize};

use crate::{
    domain::agents::{
        AgentDraft, AgentPlatform, DeleteAgentPreview, DeleteAgentResult, DeletePlanToken,
        InventoryGroup, NativeFormat, PlatformDirectory, SourceId, SourceRevision, TargetSelection,
        ValidationIssue, WritePlanToken,
    },
    error::{AppError, RecoveryAction},
    infrastructure::paths::ProjectContext,
    services::{ImportAgentResult, InventoryScan, ModelList, NativeAgentContent},
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcErrorDto {
    pub code: String,
    pub message: String,
    pub operation_id: String,
    pub field_errors: Vec<ValidationIssue>,
    pub recovery: Option<RecoveryAction>,
}

impl IpcErrorDto {
    pub fn from_error(error: AppError, operation_id: impl Into<String>) -> Self {
        Self {
            code: error.code().to_owned(),
            message: error.message,
            operation_id: operation_id.into(),
            field_errors: error.field_errors,
            recovery: error.recovery,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformRequestDto {
    pub platform: AgentPlatform,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetProjectRootRequestDto {
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectContextDto {
    pub current_project_root: Option<String>,
    pub recent_project_roots: Vec<String>,
}

impl From<ProjectContext> for ProjectContextDto {
    fn from(value: ProjectContext) -> Self {
        Self {
            current_project_root: value
                .current_project_root
                .map(|path| path.to_string_lossy().into_owned()),
            recent_project_roots: value
                .recent_project_roots
                .into_iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRequestDto {
    pub template_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePersonalTemplateRequestDto {
    pub name: String,
    pub draft: AgentDraft,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanInstalledAgentsRequestDto {
    pub platforms: Option<Vec<AgentPlatform>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRequestDto {
    pub source_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRequestDto {
    pub recovery_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportAgentRequestDto {
    pub source_id: String,
    pub expected_revision: SourceRevision,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAgentInstallRequestDto {
    pub draft: AgentDraft,
    pub targets: Vec<TargetSelection>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitAgentInstallRequestDto {
    pub write_plan_token: WritePlanToken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAgentDeleteRequestDto {
    pub source_id: String,
    pub expected_revision: SourceRevision,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitAgentDeleteRequestDto {
    pub delete_plan_token: DeletePlanToken,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAgentPreviewDto {
    pub token: DeletePlanToken,
    pub expires_at_ms: i64,
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub target_path_label: String,
    pub current_revision: SourceRevision,
}

impl From<DeleteAgentPreview> for DeleteAgentPreviewDto {
    fn from(value: DeleteAgentPreview) -> Self {
        Self {
            token: value.token,
            expires_at_ms: value.expires_at_ms,
            source_id: value.source_id,
            platform: value.platform,
            target_path_label: value.target_path_label,
            current_revision: value.current_revision,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAgentResultDto {
    pub operation_id: String,
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub target_path_label: String,
}

impl From<DeleteAgentResult> for DeleteAgentResultDto {
    fn from(value: DeleteAgentResult) -> Self {
        Self {
            operation_id: value.operation_id,
            source_id: value.source_id,
            platform: value.platform,
            target_path_label: value.target_path_label,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListCodexModelsRequestDto {
    pub force_refresh: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexModelListDto {
    pub base_url: String,
    pub models: Vec<String>,
    pub fetched_at_ms: i64,
    pub from_cache: bool,
}

impl From<ModelList> for CodexModelListDto {
    fn from(value: ModelList) -> Self {
        Self {
            base_url: value.base_url,
            models: value.models,
            fetched_at_ms: value.fetched_at_ms,
            from_cache: value.from_cache,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryScanDto {
    pub inventory_revision: String,
    pub directories: Vec<PlatformDirectory>,
    pub groups: Vec<InventoryGroup>,
}

impl From<InventoryScan> for InventoryScanDto {
    fn from(value: InventoryScan) -> Self {
        Self {
            inventory_revision: value.inventory_revision,
            directories: value.directories,
            groups: value.groups,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeAgentContentDto {
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub native_format: NativeFormat,
    pub content: String,
    pub path_label: String,
    pub revision: SourceRevision,
}

impl From<NativeAgentContent> for NativeAgentContentDto {
    fn from(value: NativeAgentContent) -> Self {
        Self {
            source_id: value.source_id,
            platform: value.platform,
            native_format: value.native_format,
            content: value.content,
            path_label: value.path_label,
            revision: value.revision,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportAgentResultDto {
    pub draft: AgentDraft,
    pub platform: AgentPlatform,
    pub source_id: SourceId,
    pub source_revision: SourceRevision,
    pub adapter_contract_version: String,
    pub preserved_fields: Vec<String>,
}

impl From<ImportAgentResult> for ImportAgentResultDto {
    fn from(value: ImportAgentResult) -> Self {
        Self {
            draft: value.draft,
            platform: value.platform,
            source_id: value.source_id,
            source_revision: value.source_revision,
            adapter_contract_version: value.adapter_contract_version,
            preserved_fields: value.preserved_fields,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::agents::{
        ClaudeOverride, DeleteAgentPreview, DeleteAgentResult, DeletePlanToken, DraftProvenance,
        PlatformOverride, PreviewBatch, PreviewTarget, ValidationIssue, ValidationSeverity,
        WritePlanToken,
    };

    #[test]
    fn import_agent_result_matches_the_shared_frontend_fixture() {
        let dto = ImportAgentResultDto {
            draft: AgentDraft {
                logical_name: "imported-agent".to_owned(),
                description: "Imported native agent.".to_owned(),
                developer_instructions:
                    "Inspect the requested work.\nReturn a verifiable result and report missing evidence."
                        .to_owned(),
                platform_overrides: BTreeMap::from([(
                    AgentPlatform::Claude,
                    PlatformOverride::Claude(ClaudeOverride::default()),
                )]),
                provenance: DraftProvenance::Imported {
                    source_id: "source-id".to_owned(),
                    expected_revision: "revision".to_owned(),
                },
            },
            platform: AgentPlatform::Claude,
            source_id: SourceId("source-id".to_owned()),
            source_revision: SourceRevision("revision".to_owned()),
            adapter_contract_version: "claude-subagent-2026-07".to_owned(),
            preserved_fields: vec!["unknown_field".to_owned()],
        };
        let actual = serde_json::to_value(dto).expect("DTO serializes");
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/import-agent-result-claude.json"
        ))
        .expect("shared fixture parses");

        assert_eq!(actual, expected);
    }

    #[test]
    fn platform_directory_matches_the_shared_frontend_fixture() {
        let directory = PlatformDirectory {
            platform: AgentPlatform::Claude,
            scope: crate::domain::agents::DirectoryScope::Personal,
            absolute_path: "/Users/example/.claude/agents".to_owned(),
            source: crate::domain::agents::DirectorySource::Default,
            availability: crate::domain::agents::DirectoryAvailability::Missing,
            platform_detected: true,
            can_read: false,
            can_write: false,
        };
        let actual = serde_json::to_value(directory).expect("directory serializes");
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/platform-directory-claude.json"
        ))
        .expect("shared fixture parses");

        assert_eq!(actual, expected);
    }

    #[test]
    fn preview_batch_matches_the_shared_frontend_fixture() {
        let batch = PreviewBatch {
            token: WritePlanToken("write-plan-token".to_owned()),
            expires_at_ms: 1_753_000_600_000,
            targets: vec![PreviewTarget {
                platform: AgentPlatform::Codex,
                scope: crate::domain::agents::DirectoryScope::Personal,
                target_path: "~/.codex/agents/explorer.toml".to_owned(),
                native_format: NativeFormat::Toml,
                native_content: "name = \"explorer\"\n".to_owned(),
                unified_diff: String::new(),
                current_revision: None,
                will_create_directory: true,
                will_create_backup: false,
                conflict_detected: false,
                validation_issues: Vec::new(),
                capability_issues: Vec::new(),
            }],
            draft_issues: vec![ValidationIssue {
                code: "agent.codex_builtin_shadowed".to_owned(),
                field: "logicalName".to_owned(),
                native_field: Some("name".to_owned()),
                message:
                    "「explorer」是 Codex 内置 agent，同名安装后会遮蔽内置行为（自定义优先）。"
                        .to_owned(),
                severity: ValidationSeverity::Warning,
            }],
        };
        let actual = serde_json::to_value(batch).expect("preview batch serializes");
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/preview-batch-codex.json"
        ))
        .expect("shared preview fixture parses");

        assert_eq!(actual, expected);
    }

    #[test]
    fn project_context_matches_the_shared_frontend_fixture() {
        let dto = ProjectContextDto::from(ProjectContext {
            current_project_root: Some(std::path::PathBuf::from(
                "/Users/example/workspace/demo-project",
            )),
            recent_project_roots: vec![
                std::path::PathBuf::from("/Users/example/workspace/demo-project"),
                std::path::PathBuf::from("/Users/example/workspace/older-project"),
            ],
        });
        let actual = serde_json::to_value(dto).expect("project context serializes");
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/project-context.json"))
                .expect("shared project context fixture parses");

        assert_eq!(actual, expected);
    }

    #[test]
    fn target_selection_defaults_to_the_personal_scope() {
        let selection: TargetSelection = serde_json::from_value(serde_json::json!({
            "platform": "codex",
            "conflictAction": "fail"
        }))
        .expect("scope-less selection deserializes");

        assert_eq!(
            selection.scope,
            crate::domain::agents::DirectoryScope::Personal
        );
    }

    #[test]
    fn recovery_action_struct_fields_use_camel_case() {
        let error = AppError::new(
            crate::error::AppErrorKind::RollbackFailed,
            "rollback failed",
        )
        .with_recovery(RecoveryAction::RevealRecoveryDirectory {
            recovery_id: "operation-id".to_owned(),
        });
        let serialized = serde_json::to_value(IpcErrorDto::from_error(error, "operation-id"))
            .expect("IPC error serializes");

        assert_eq!(
            serialized["recovery"],
            serde_json::json!({
                "action": "revealRecoveryDirectory",
                "recoveryId": "operation-id"
            })
        );
    }

    #[test]
    fn delete_agent_contract_matches_the_shared_frontend_fixture() {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Fixture {
            preview_request: PreviewAgentDeleteRequestDto,
            commit_request: CommitAgentDeleteRequestDto,
            preview: DeleteAgentPreviewDto,
            result: DeleteAgentResultDto,
        }

        let fixture = Fixture {
            preview_request: PreviewAgentDeleteRequestDto {
                source_id: "src_0123456789abcdef01234567".to_owned(),
                expected_revision: SourceRevision("revision-1".to_owned()),
            },
            commit_request: CommitAgentDeleteRequestDto {
                delete_plan_token: DeletePlanToken("delete-plan-token".to_owned()),
            },
            preview: DeleteAgentPreviewDto::from(DeleteAgentPreview {
                token: DeletePlanToken("delete-plan-token".to_owned()),
                expires_at_ms: 1_753_000_600_000,
                source_id: SourceId("src_0123456789abcdef01234567".to_owned()),
                platform: AgentPlatform::Codex,
                target_path_label: "~/.codex/agents/code_mapper.toml".to_owned(),
                current_revision: SourceRevision("revision-1".to_owned()),
            }),
            result: DeleteAgentResultDto::from(DeleteAgentResult {
                operation_id: "01234567-89ab-4cde-8fab-0123456789ab".to_owned(),
                source_id: SourceId("src_0123456789abcdef01234567".to_owned()),
                platform: AgentPlatform::Codex,
                target_path_label: "~/.codex/agents/code_mapper.toml".to_owned(),
            }),
        };
        let actual = serde_json::to_value(fixture).expect("delete fixture serializes");
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/delete-agent-contract.json"
        ))
        .expect("shared delete fixture parses");

        assert_eq!(actual, expected);
    }

    #[test]
    fn codex_model_list_dto_serializes_with_camel_case_keys() {
        let dto = CodexModelListDto {
            base_url: "https://api.openai.com/v1".to_owned(),
            models: vec!["gpt-5.4".to_owned(), "gpt-5.4-mini".to_owned()],
            fetched_at_ms: 1_234_000,
            from_cache: true,
        };
        let serialized = serde_json::to_value(dto).expect("model list DTO serializes");

        assert_eq!(
            serialized,
            serde_json::json!({
                "baseUrl": "https://api.openai.com/v1",
                "models": ["gpt-5.4", "gpt-5.4-mini"],
                "fetchedAtMs": 1_234_000,
                "fromCache": true
            })
        );
    }

    #[test]
    fn list_codex_models_request_accepts_camel_case_keys() {
        let request: ListCodexModelsRequestDto =
            serde_json::from_value(serde_json::json!({ "forceRefresh": true }))
                .expect("request DTO deserializes");

        assert!(request.force_refresh);
    }
}
