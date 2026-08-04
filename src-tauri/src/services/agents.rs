use std::{
    collections::{BTreeMap, BTreeSet},
    fs::Permissions,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use similar::TextDiff;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::{
    adapters::agents::AdapterRegistry,
    domain::{
        agents::{
            validate_agent_draft, AgentDraft, AgentPlatform, BatchCommitResult, ConflictAction,
            DeleteAgentPreview, DeleteAgentResult, DeletePlanToken, DirectoryScope,
            DiscoveredAgent, DraftProvenance, InventoryGroup, NativeFormat, OwnershipStatus,
            ParseStatus, PlatformDirectory, PreviewBatch, PreviewTarget, SourceId, SourceRevision,
            TargetSelection, ValidationSeverity, WritePlanToken,
        },
        ports::Clock,
    },
    error::{AppError, AppErrorKind, RecoveryAction},
    infrastructure::{
        database::{Database, ImportedSourceRecord},
        delete_plan_store::{DeletePlanStore, StoredDeletePlan},
        filesystem::{
            content_revision, ensure_safe_root, hash_bytes, hash_path,
            resolve_existing_regular_file, write_atomic,
        },
        paths::PlatformPathResolver,
        source_registry::{RegisteredSource, SourceRegistry},
        transaction::BatchTransactionCoordinator,
        write_plan_store::{StoredTargetPlan, WritePlanStore},
    },
};

#[derive(Debug, Clone)]
pub struct InventoryScan {
    pub inventory_revision: String,
    pub directories: Vec<PlatformDirectory>,
    pub groups: Vec<InventoryGroup>,
}

#[derive(Debug, Clone)]
pub struct NativeAgentContent {
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub native_format: NativeFormat,
    pub content: String,
    pub path_label: String,
    pub revision: SourceRevision,
}

#[derive(Debug, Clone)]
pub struct ImportAgentResult {
    pub draft: AgentDraft,
    pub platform: AgentPlatform,
    pub source_id: SourceId,
    pub source_revision: SourceRevision,
    pub adapter_contract_version: String,
    pub preserved_fields: Vec<String>,
}

#[derive(Clone)]
pub struct AgentApplicationService {
    adapters: AdapterRegistry,
    paths: Arc<PlatformPathResolver>,
    database: Arc<Database>,
    sources: Arc<SourceRegistry>,
    write_plans: Arc<WritePlanStore>,
    delete_plans: Arc<DeletePlanStore>,
    transaction: Arc<BatchTransactionCoordinator>,
    managed_sources_root: PathBuf,
    clock: Arc<dyn Clock>,
}

pub struct AgentServiceDependencies {
    pub adapters: AdapterRegistry,
    pub paths: Arc<PlatformPathResolver>,
    pub database: Arc<Database>,
    pub sources: Arc<SourceRegistry>,
    pub write_plans: Arc<WritePlanStore>,
    pub delete_plans: Arc<DeletePlanStore>,
    pub transaction: Arc<BatchTransactionCoordinator>,
    pub managed_sources_root: PathBuf,
    pub clock: Arc<dyn Clock>,
}

impl AgentApplicationService {
    pub fn new(dependencies: AgentServiceDependencies) -> Self {
        let AgentServiceDependencies {
            adapters,
            paths,
            database,
            sources,
            write_plans,
            delete_plans,
            transaction,
            managed_sources_root,
            clock,
        } = dependencies;
        Self {
            adapters,
            paths,
            database,
            sources,
            write_plans,
            delete_plans,
            transaction,
            managed_sources_root,
            clock,
        }
    }

    pub fn scan_installed_agents(
        &self,
        requested_platforms: Option<Vec<AgentPlatform>>,
    ) -> Result<InventoryScan, AppError> {
        let platforms = normalize_platforms(requested_platforms);
        let imported = self
            .database
            .imported_path_hashes()?
            .into_iter()
            .collect::<BTreeSet<_>>();
        let directories = platforms
            .iter()
            .map(|platform| self.paths.resolve(*platform))
            .collect::<Result<Vec<_>, AppError>>()?;
        let mut discovered = Vec::new();
        let mut registered = Vec::new();

        for platform in platforms.iter().copied() {
            let adapter = self.adapters.get(platform);
            let adapter_platform = adapter.platform();
            for (scope, root) in self.paths.scoped_roots(platform)? {
                if !root.exists() {
                    continue;
                }
                ensure_safe_root(&root)?;
                for entry in WalkDir::new(&root)
                    .min_depth(1)
                    .max_depth(16)
                    .follow_links(false)
                {
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(error) => {
                            tracing::warn!(
                                platform = %platform,
                                error_kind = ?error.io_error().map(std::io::Error::kind),
                                "inventory entry could not be inspected"
                            );
                            continue;
                        }
                    };
                    if !entry.file_type().is_file()
                        || entry.path().extension().and_then(|value| value.to_str())
                            != Some(adapter_platform.extension())
                    {
                        continue;
                    }
                    let path = entry.path().to_path_buf();
                    let path_hash = hash_path(&path)?;
                    let source_id = SourceId(format!("src_{}", &path_hash[..24]));
                    let path_label = self.paths.path_label(&path);
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            let revision = content_revision(&bytes);
                            let parse = adapter.parse(
                                &bytes,
                                path.file_name()
                                    .and_then(|value| value.to_str())
                                    .unwrap_or("agent"),
                            );
                            let (logical_name, description, parse_status, error_code) = match parse
                            {
                                Ok(parsed) => (
                                    parsed.draft.logical_name,
                                    Some(parsed.draft.description),
                                    if parsed.editable {
                                        ParseStatus::Valid
                                    } else {
                                        ParseStatus::ReadOnlyUnsupported
                                    },
                                    None,
                                ),
                                Err(error) => (
                                    file_stem_or_unknown(&path),
                                    None,
                                    ParseStatus::Invalid,
                                    Some(error.code().to_owned()),
                                ),
                            };
                            discovered.push(DiscoveredAgent {
                                source_id: source_id.clone(),
                                platform: adapter_platform,
                                scope,
                                logical_name,
                                description,
                                revision: revision.clone(),
                                path_label,
                                parse_status,
                                ownership: if imported.contains(&path_hash) {
                                    OwnershipStatus::Imported
                                } else {
                                    OwnershipStatus::External
                                },
                                error_code,
                                compatibility_exposure: false,
                            });
                            registered.push(RegisteredSource {
                                id: source_id,
                                platform: adapter_platform,
                                path,
                                revision,
                            });
                        }
                        Err(error) => {
                            discovered.push(DiscoveredAgent {
                                source_id,
                                platform: adapter_platform,
                                scope,
                                logical_name: file_stem_or_unknown(&path),
                                description: None,
                                revision: SourceRevision("unreadable".to_owned()),
                                path_label,
                                parse_status: ParseStatus::Invalid,
                                ownership: OwnershipStatus::External,
                                error_code: Some(
                                    if error.kind() == std::io::ErrorKind::PermissionDenied {
                                        "agent.permission_denied".to_owned()
                                    } else {
                                        "agent.discovery_failed".to_owned()
                                    },
                                ),
                                compatibility_exposure: false,
                            });
                        }
                    }
                }
            }
        }

        discovered.sort_by(|left, right| {
            left.logical_name
                .cmp(&right.logical_name)
                .then(left.platform.cmp(&right.platform))
                .then(left.path_label.cmp(&right.path_label))
        });
        self.sources.replace_platforms(&platforms, registered);
        let inventory_revision = inventory_revision(&discovered);
        let groups = group_inventory(discovered);

        Ok(InventoryScan {
            inventory_revision,
            directories,
            groups,
        })
    }

    pub fn get_agent_native_content(
        &self,
        source_id: &str,
    ) -> Result<NativeAgentContent, AppError> {
        let source = self.sources.get(source_id)?;
        let bytes = std::fs::read(&source.path)
            .map_err(|error| map_read_error(error, "无法读取原生 Agent 文件。"))?;
        let revision = content_revision(&bytes);
        if revision != source.revision {
            return Err(AppError::new(
                AppErrorKind::SourceChanged,
                "原生 Agent 文件已在外部修改，请刷新库存。",
            )
            .with_recovery(RecoveryAction::Refresh));
        }
        let content = String::from_utf8(bytes).map_err(|source| {
            AppError::new(
                AppErrorKind::LossyRoundTripBlocked,
                "原生 Agent 文件不是有效 UTF-8。",
            )
            .with_source(source)
        })?;
        Ok(NativeAgentContent {
            source_id: source.id,
            platform: source.platform,
            native_format: self.adapters.get(source.platform).native_format(),
            content,
            path_label: self.paths.path_label(&source.path),
            revision,
        })
    }

    pub fn import_agent_for_editing(
        &self,
        source_id: &str,
        expected_revision: &SourceRevision,
    ) -> Result<ImportAgentResult, AppError> {
        let source = self.sources.get(source_id)?;
        let bytes = std::fs::read(&source.path)
            .map_err(|error| map_read_error(error, "无法读取待导入的原生 Agent 文件。"))?;
        let revision = content_revision(&bytes);
        if &revision != expected_revision || revision != source.revision {
            return Err(AppError::new(
                AppErrorKind::SourceChanged,
                "原生 Agent 文件已变化，未执行导入。",
            )
            .with_recovery(RecoveryAction::Refresh));
        }
        let adapter = self.adapters.get(source.platform);
        let mut parsed = adapter.parse(
            &bytes,
            source
                .path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("agent"),
        )?;
        if !parsed.editable {
            return Err(AppError::new(
                AppErrorKind::LossyRoundTripBlocked,
                parsed
                    .blocked_reason
                    .unwrap_or_else(|| "该文件无法证明安全 round-trip，只能只读查看。".to_owned()),
            ));
        }
        let snapshot_id = Uuid::new_v4().to_string();
        let snapshot_directory = self.managed_sources_root.join(source_id);
        let snapshot_path =
            snapshot_directory.join(format!("{}.{}", snapshot_id, source.platform.extension()));
        write_atomic(&snapshot_path, &bytes)?;
        std::fs::set_permissions(&snapshot_path, Permissions::from_mode(0o600)).map_err(
            |source| {
                AppError::new(
                    AppErrorKind::PermissionDenied,
                    "无法限制导入快照的文件权限。",
                )
                .with_source(source)
            },
        )?;
        let path_hash = hash_path(&source.path)?;
        self.database.record_import(ImportedSourceRecord {
            id: source_id,
            platform: source.platform,
            path_hash: &path_hash,
            revision: &revision.0,
            adapter_contract_version: adapter.contract_version(),
            snapshot_id: &snapshot_id,
            imported_at_ms: self.clock.now_ms(),
        })?;
        parsed.draft.provenance = DraftProvenance::Imported {
            source_id: source_id.to_owned(),
            expected_revision: revision.0.clone(),
        };
        Ok(ImportAgentResult {
            draft: parsed.draft,
            platform: source.platform,
            source_id: source.id,
            source_revision: revision,
            adapter_contract_version: adapter.contract_version().to_owned(),
            preserved_fields: parsed.preserved_fields,
        })
    }

    pub fn preview_agent_delete(
        &self,
        source_id: &str,
        expected_revision: &SourceRevision,
    ) -> Result<DeleteAgentPreview, AppError> {
        let source = self.sources.get(source_id).map_err(|error| {
            AppError::new(
                AppErrorKind::NotFound,
                "待删除来源已不在当前列表中，请刷新。",
            )
            .with_recovery(RecoveryAction::Refresh)
            .with_source(error)
        })?;
        let (scope, root) = self
            .paths
            .owning_scoped_root(source.platform, &source.path)?;
        let resolved = resolve_existing_regular_file(&root, &source.path)
            .map_err(map_delete_preview_path_error)?;
        let bytes = std::fs::read(&resolved).map_err(map_delete_preview_read_error)?;
        let current_revision = content_revision(&bytes);
        if expected_revision != &source.revision || current_revision != source.revision {
            return Err(AppError::new(
                AppErrorKind::SourceChanged,
                "原生 Agent 文件已变化，请刷新列表后重新删除。",
            )
            .with_recovery(RecoveryAction::Refresh));
        }
        let plan = StoredDeletePlan {
            source_id: source.id.clone(),
            platform: source.platform,
            scope,
            root,
            target: source.path.clone(),
            expected_revision: current_revision.clone(),
            expires_at_ms: 0,
        };
        let (token, expires_at_ms) = self.delete_plans.create(plan);
        tracing::info!(
            operation = "preview_agent_delete",
            platform = %source.platform,
            source_id = %source.id.0,
            path_label = %self.paths.path_label(&source.path),
            outcome = "ready",
            "native agent delete preview created"
        );
        Ok(DeleteAgentPreview {
            token,
            expires_at_ms,
            source_id: source.id,
            platform: source.platform,
            target_path_label: self.paths.path_label(&source.path),
            current_revision,
        })
    }

    pub fn commit_agent_delete(
        &self,
        token: &DeletePlanToken,
    ) -> Result<DeleteAgentResult, AppError> {
        let plan = self.delete_plans.take(token)?;
        let registered = self.sources.get(&plan.source_id.0).map_err(|error| {
            AppError::new(
                AppErrorKind::SourceChanged,
                "待删除来源已刷新，请重新检查。",
            )
            .with_recovery(RecoveryAction::Refresh)
            .with_source(error)
        })?;
        if registered.platform != plan.platform
            || registered.path != plan.target
            || registered.revision != plan.expected_revision
        {
            return Err(AppError::new(
                AppErrorKind::SourceChanged,
                "待删除来源已刷新，请重新检查。",
            )
            .with_recovery(RecoveryAction::Refresh));
        }
        let target_path_hash = hash_path(&plan.target)?;
        let result = self.transaction.commit_delete(plan)?;
        self.sources.remove(&result.source_id.0);
        if let Err(error) = self
            .database
            .delete_imported_source_by_path_hash(&target_path_hash)
        {
            tracing::warn!(
                operation_id = %result.operation_id,
                platform = %result.platform,
                source_id = %result.source_id.0,
                path_label = %result.target_path_label,
                error_code = error.code(),
                "derived source metadata cleanup failed after verified delete"
            );
        }
        Ok(result)
    }

    pub fn preview_agent_install(
        &self,
        draft: AgentDraft,
        targets: Vec<TargetSelection>,
    ) -> Result<PreviewBatch, AppError> {
        let draft_issues = validate_agent_draft(&draft);
        if draft_issues
            .iter()
            .any(|issue| issue.severity == ValidationSeverity::Error)
        {
            return Err(AppError::validation(draft_issues));
        }
        if targets.is_empty() {
            return Err(AppError::new(
                AppErrorKind::Validation,
                "至少选择一个目标平台。",
            ));
        }
        let mut seen_targets = BTreeSet::new();
        for target in &targets {
            if target.scope == DirectoryScope::Project && target.platform != AgentPlatform::Codex {
                return Err(AppError::new(
                    AppErrorKind::Validation,
                    "项目作用域目前仅支持 Codex。",
                ));
            }
            if !seen_targets.insert((target.platform, target.scope)) {
                return Err(AppError::new(
                    AppErrorKind::Validation,
                    "同一目标平台的同一作用域只能选择一次。",
                ));
            }
        }

        let imported_source = self.resolve_imported_source(&draft)?;
        if let Some(source) = imported_source.as_ref() {
            if targets.len() != 1 || targets[0].platform != source.platform {
                return Err(AppError::new(
                    AppErrorKind::Validation,
                    "导入文件首版只能写回原平台；如需生成其他平台，请先保存为个人模板。",
                ));
            }
        }
        let mut stored_targets = Vec::new();
        let mut preview_targets = Vec::new();

        for selection in targets {
            let adapter = self.adapters.get(selection.platform);
            let validation_issues = adapter.validate_draft(&draft);
            if validation_issues
                .iter()
                .any(|issue| issue.severity == ValidationSeverity::Error)
            {
                return Err(AppError::validation(validation_issues));
            }
            let is_source_update = imported_source
                .as_ref()
                .is_some_and(|source| source.platform == selection.platform);
            // A first-version write-back targets the file it was imported
            // from, so its scope is derived from the owning root rather
            // than from the selection.
            let (scope, root) = if is_source_update {
                let source = imported_source
                    .as_ref()
                    .ok_or_else(|| AppError::new(AppErrorKind::Internal, "导入来源状态不一致。"))?;
                self.paths
                    .owning_scoped_root(selection.platform, &source.path)?
            } else {
                (
                    selection.scope,
                    self.paths
                        .root_path_scoped(selection.platform, selection.scope)?,
                )
            };
            if root.exists() {
                ensure_safe_root(&root)?;
            }
            let target_path = if is_source_update {
                let source = imported_source
                    .as_ref()
                    .ok_or_else(|| AppError::new(AppErrorKind::Internal, "导入来源状态不一致。"))?;
                source.path.clone()
            } else {
                root.join(format!(
                    "{}.{}",
                    draft.logical_name,
                    selection.platform.extension()
                ))
            };
            if target_path.parent() != Some(root.as_path()) {
                return Err(AppError::new(
                    AppErrorKind::UnsafePath,
                    "目标路径不在已解析平台目录内。",
                ));
            }
            let existing = read_optional(&target_path)?;
            if is_source_update {
                let source = imported_source
                    .as_ref()
                    .ok_or_else(|| AppError::new(AppErrorKind::Internal, "导入来源状态不一致。"))?;
                let current = existing.as_deref().ok_or_else(|| {
                    AppError::new(
                        AppErrorKind::SourceChanged,
                        "导入来源已被删除，请刷新并重新导入。",
                    )
                    .with_recovery(RecoveryAction::Refresh)
                })?;
                if content_revision(current) != source.revision {
                    return Err(AppError::new(
                        AppErrorKind::SourceChanged,
                        "导入来源在导入后发生变化，请刷新并重新导入。",
                    )
                    .with_recovery(RecoveryAction::Refresh));
                }
                let parsed = adapter.parse(
                    current,
                    source
                        .path
                        .file_name()
                        .and_then(|value| value.to_str())
                        .unwrap_or("agent"),
                )?;
                if parsed.draft.logical_name != draft.logical_name {
                    return Err(AppError::new(
                        AppErrorKind::Validation,
                        "导入文件首版不支持改名写回；请保持原名称或另存为新模板。",
                    ));
                }
            }
            let expected_revision = existing.as_deref().map(content_revision);
            let rendered = adapter.render(&draft, existing.as_deref())?;
            let proposed = String::from_utf8(rendered.bytes.clone()).map_err(|source| {
                AppError::new(AppErrorKind::Internal, "适配器生成了非 UTF-8 内容。")
                    .with_source(source)
            })?;
            let current = existing
                .as_ref()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .unwrap_or_default();
            let conflict_detected = existing.is_some() && !is_source_update;
            let will_create_backup = existing.is_some()
                && (is_source_update
                    || selection.conflict_action == ConflictAction::ReplaceAfterBackup);
            preview_targets.push(PreviewTarget {
                platform: selection.platform,
                scope,
                target_path: self.paths.path_label(&target_path),
                native_format: rendered.native_format,
                native_content: proposed.clone(),
                unified_diff: unified_diff(&current, &proposed),
                current_revision: expected_revision.clone(),
                will_create_directory: !root.exists(),
                will_create_backup,
                conflict_detected,
                validation_issues: Vec::new(),
                capability_issues: rendered.capability_issues.clone(),
            });
            stored_targets.push(StoredTargetPlan {
                platform: selection.platform,
                scope,
                root,
                target: target_path,
                rendered_bytes: rendered.bytes,
                expected_revision,
                conflict_action: selection.conflict_action,
                is_source_update,
            });
        }

        let (token, expires_at_ms) = self.write_plans.create(stored_targets);
        Ok(PreviewBatch {
            token,
            expires_at_ms,
            targets: preview_targets,
            draft_issues,
        })
    }

    pub fn commit_agent_install(
        &self,
        token: &WritePlanToken,
    ) -> Result<BatchCommitResult, AppError> {
        let plan = self.write_plans.take(token)?;
        self.transaction.commit(plan)
    }

    pub fn source_path(&self, source_id: &str) -> Result<PathBuf, AppError> {
        Ok(self.sources.get(source_id)?.path)
    }

    pub fn recovery_path(&self, recovery_id: &str) -> Result<PathBuf, AppError> {
        self.transaction.recovery_path(recovery_id)
    }

    fn resolve_imported_source(
        &self,
        draft: &AgentDraft,
    ) -> Result<Option<RegisteredSource>, AppError> {
        let DraftProvenance::Imported {
            source_id,
            expected_revision,
        } = &draft.provenance
        else {
            return Ok(None);
        };
        let source = self.sources.get(source_id)?;
        if source.revision.0 != *expected_revision {
            return Err(AppError::new(
                AppErrorKind::SourceChanged,
                "导入来源已经变化，请重新导入。",
            )
            .with_recovery(RecoveryAction::Refresh));
        }
        Ok(Some(source))
    }
}

fn normalize_platforms(requested_platforms: Option<Vec<AgentPlatform>>) -> Vec<AgentPlatform> {
    let mut values = requested_platforms.unwrap_or_else(|| AgentPlatform::ALL.to_vec());
    if values.is_empty() {
        values = AgentPlatform::ALL.to_vec();
    }
    values.sort();
    values.dedup();
    values
}

fn group_inventory(discovered: Vec<DiscoveredAgent>) -> Vec<InventoryGroup> {
    let mut grouped = BTreeMap::<String, Vec<DiscoveredAgent>>::new();
    for source in discovered {
        grouped
            .entry(source.logical_name.clone())
            .or_default()
            .push(source);
    }
    grouped
        .into_iter()
        .map(|(logical_name, sources)| {
            // Cross-scope variants of the same logical agent are normal;
            // only duplicates inside one (platform, scope) root conflict.
            let mut counts = BTreeMap::<(AgentPlatform, DirectoryScope), usize>::new();
            for source in &sources {
                if !source.compatibility_exposure {
                    *counts.entry((source.platform, source.scope)).or_default() += 1;
                }
            }
            let has_conflict = counts.values().any(|count| *count > 1);
            InventoryGroup {
                logical_name,
                sources,
                has_conflict,
            }
        })
        .collect()
}

fn inventory_revision(discovered: &[DiscoveredAgent]) -> String {
    let canonical = discovered
        .iter()
        .map(|source| {
            format!(
                "{}:{}:{}:{}",
                source.source_id.0,
                source.platform,
                source.scope.as_str(),
                source.revision.0
            )
        })
        .collect::<Vec<_>>()
        .join("|");
    hash_bytes(canonical.as_bytes())
}

fn unified_diff(current: &str, proposed: &str) -> String {
    TextDiff::from_lines(current, proposed)
        .unified_diff()
        .context_radius(3)
        .header("current", "proposed")
        .to_string()
}

fn file_stem_or_unknown(path: &Path) -> String {
    path.file_stem()
        .and_then(|value| value.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| "unknown-agent".to_owned())
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, AppError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(map_read_error(error, "无法读取目标 Agent 文件。")),
    }
}

fn map_delete_preview_path_error(mut error: AppError) -> AppError {
    match error.kind {
        AppErrorKind::PathMissing => {
            error.kind = AppErrorKind::SourceChanged;
            error.message = "原生 Agent 文件已移动或删除，请刷新列表。".to_owned();
            error.recovery = Some(RecoveryAction::Refresh);
        }
        AppErrorKind::PermissionDenied => {
            error.recovery = Some(RecoveryAction::Retry);
        }
        AppErrorKind::UnsafePath => {
            error.recovery = Some(RecoveryAction::Refresh);
        }
        _ => {}
    }
    error
}

fn map_delete_preview_read_error(error: std::io::Error) -> AppError {
    match error.kind() {
        std::io::ErrorKind::NotFound => AppError::new(
            AppErrorKind::SourceChanged,
            "原生 Agent 文件已移动或删除，请刷新列表。",
        )
        .with_recovery(RecoveryAction::Refresh)
        .with_source(error),
        std::io::ErrorKind::PermissionDenied => AppError::new(
            AppErrorKind::PermissionDenied,
            "没有权限读取待删除的原生 Agent 文件。",
        )
        .with_recovery(RecoveryAction::Retry)
        .with_source(error),
        _ => AppError::new(AppErrorKind::Internal, "读取待删除文件失败。")
            .with_recovery(RecoveryAction::Retry)
            .with_source(error),
    }
}

fn map_read_error(error: std::io::Error, message: &str) -> AppError {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        AppError::new(AppErrorKind::PermissionDenied, message).with_source(error)
    } else {
        AppError::new(AppErrorKind::Internal, message).with_source(error)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use tempfile::{tempdir, TempDir};

    use super::*;
    use crate::{
        domain::{
            agents::{
                ClaudeOverride, CodexOverride, CommitTargetStatus, CursorOverride, PlatformOverride,
            },
            ports::Clock,
        },
        infrastructure::{
            database::Database,
            delete_plan_store::DeletePlanStore,
            source_registry::{RegisteredSource, SourceRegistry},
            transaction::BatchTransactionCoordinator,
            write_plan_store::WritePlanStore,
        },
    };

    #[derive(Debug)]
    struct FixedClock;

    impl Clock for FixedClock {
        fn now_ms(&self) -> i64 {
            1_000
        }
    }

    struct TestHarness {
        service: AgentApplicationService,
    }

    impl TestHarness {
        fn new(temporary: &TempDir) -> Self {
            let home = temporary.path().join("home");
            std::fs::create_dir_all(&home).expect("temporary home creates");
            let clock = Arc::new(FixedClock);
            let database = Arc::new(Database::in_memory().expect("database initializes"));
            let paths = Arc::new(PlatformPathResolver::new(
                home,
                database.clone(),
                clock.clone(),
            ));
            let sources = Arc::new(SourceRegistry::default());
            let write_plans = Arc::new(WritePlanStore::new(clock.clone()));
            let delete_plans = Arc::new(DeletePlanStore::new(clock.clone()));
            let adapters = AdapterRegistry::default();
            let transaction = Arc::new(BatchTransactionCoordinator::new(
                paths.clone(),
                adapters.clone(),
                database.clone(),
                temporary.path().join("backups"),
                clock.clone(),
            ));
            let service = AgentApplicationService::new(AgentServiceDependencies {
                adapters,
                paths,
                database,
                sources,
                write_plans,
                delete_plans,
                transaction,
                managed_sources_root: temporary.path().join("managed-sources"),
                clock,
            });
            Self { service }
        }

        fn write_native_agent(&self, draft: &AgentDraft, platform: AgentPlatform) -> PathBuf {
            self.write_native_agent_scoped(draft, platform, DirectoryScope::Personal)
        }

        fn write_native_agent_scoped(
            &self,
            draft: &AgentDraft,
            platform: AgentPlatform,
            scope: DirectoryScope,
        ) -> PathBuf {
            let adapter = self.service.adapters.get(platform);
            let rendered = adapter.render(draft, None).expect("native agent renders");
            let root = self
                .service
                .paths
                .root_path_scoped(platform, scope)
                .expect("platform root resolves");
            std::fs::create_dir_all(&root).expect("platform root creates");
            let path = root.join(rendered.file_name);
            std::fs::write(&path, rendered.bytes).expect("native agent writes");
            path
        }
    }

    fn sample_draft() -> AgentDraft {
        AgentDraft {
            logical_name: "test-agent".to_owned(),
            description: "Use this agent for contract tests.".to_owned(),
            developer_instructions:
                "Inspect the requested work.\nReturn a verifiable result and report missing evidence."
                    .to_owned(),
            platform_overrides: BTreeMap::from([
                (
                    AgentPlatform::Claude,
                    PlatformOverride::Claude(ClaudeOverride::default()),
                ),
                (
                    AgentPlatform::Codex,
                    PlatformOverride::Codex(CodexOverride::default()),
                ),
                (
                    AgentPlatform::Cursor,
                    PlatformOverride::Cursor(CursorOverride::default()),
                ),
            ]),
            provenance: DraftProvenance::BuiltinTemplate {
                template_id: "test-template".to_owned(),
                template_version: "1.0.0".to_owned(),
            },
        }
    }

    #[test]
    fn preview_surfaces_builtin_shadow_warnings_without_blocking() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let mut draft = sample_draft();
        draft.logical_name = "explorer".to_owned();

        let preview = harness
            .service
            .preview_agent_install(
                draft,
                vec![TargetSelection {
                    platform: AgentPlatform::Codex,
                    scope: DirectoryScope::Personal,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect("a warning-level issue must not block the preview");

        assert_eq!(preview.draft_issues.len(), 1);
        assert_eq!(preview.draft_issues[0].code, "agent.codex_builtin_shadowed");
        assert_eq!(
            preview.draft_issues[0].severity,
            ValidationSeverity::Warning
        );
        assert_eq!(preview.targets.len(), 1);
    }

    fn discovered_source(scan: &InventoryScan, platform: AgentPlatform) -> DiscoveredAgent {
        scan.groups
            .iter()
            .flat_map(|group| &group.sources)
            .find(|source| source.platform == platform)
            .cloned()
            .expect("platform source is discovered")
    }

    #[test]
    fn project_scope_scan_install_and_delete_round_trip() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let project = temporary.path().join("workspace/demo-project");
        std::fs::create_dir_all(&project).expect("project root creates");
        harness
            .service
            .paths
            .set_current_project(&project)
            .expect("current project persists");

        // Install into the project scope.
        let preview = harness
            .service
            .preview_agent_install(
                sample_draft(),
                vec![TargetSelection {
                    platform: AgentPlatform::Codex,
                    scope: DirectoryScope::Project,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect("project-scope preview succeeds");
        assert_eq!(preview.targets.len(), 1);
        assert_eq!(preview.targets[0].scope, DirectoryScope::Project);
        assert_eq!(
            preview.targets[0].target_path,
            "demo-project/.codex/agents/test-agent.toml"
        );
        harness
            .service
            .commit_agent_install(&preview.token)
            .expect("project-scope batch commits");
        assert!(project.join(".codex/agents/test-agent.toml").is_file());

        // The scan reports the project source with its scope.
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");
        let source = discovered_source(&scan, AgentPlatform::Codex);
        assert_eq!(source.scope, DirectoryScope::Project);
        assert_eq!(
            source.path_label,
            "demo-project/.codex/agents/test-agent.toml"
        );

        // Delete resolves the project root as the owning root.
        let delete_preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("project-scope delete preview succeeds");
        harness
            .service
            .commit_agent_delete(&delete_preview.token)
            .expect("project-scope delete commits");
        assert!(!project.join(".codex/agents/test-agent.toml").exists());
    }

    #[test]
    fn personal_and_project_sources_with_the_same_name_do_not_conflict() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let project = temporary.path().join("demo-project");
        std::fs::create_dir_all(&project).expect("project root creates");
        harness
            .service
            .paths
            .set_current_project(&project)
            .expect("current project persists");
        let draft = sample_draft();
        harness.write_native_agent(&draft, AgentPlatform::Codex);
        harness.write_native_agent_scoped(&draft, AgentPlatform::Codex, DirectoryScope::Project);

        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");

        let group = scan
            .groups
            .iter()
            .find(|group| group.logical_name == "test-agent")
            .expect("logical agent group exists");
        assert_eq!(group.sources.len(), 2);
        assert!(!group.has_conflict);
        assert_eq!(
            group
                .sources
                .iter()
                .filter(|source| source.scope == DirectoryScope::Project)
                .count(),
            1
        );
    }

    #[test]
    fn project_scope_preview_requires_codex_and_a_current_project() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);

        let no_project_error = harness
            .service
            .preview_agent_install(
                sample_draft(),
                vec![TargetSelection {
                    platform: AgentPlatform::Codex,
                    scope: DirectoryScope::Project,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect_err("project scope without a current project is rejected");
        assert_eq!(no_project_error.kind, AppErrorKind::Validation);

        let platform_error = harness
            .service
            .preview_agent_install(
                sample_draft(),
                vec![TargetSelection {
                    platform: AgentPlatform::Claude,
                    scope: DirectoryScope::Project,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect_err("project scope is Codex-only for now");
        assert_eq!(platform_error.kind, AppErrorKind::Validation);
    }

    #[test]
    fn switching_the_current_project_invalidates_a_project_scope_plan() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let first_project = temporary.path().join("first-project");
        let second_project = temporary.path().join("second-project");
        std::fs::create_dir_all(&first_project).expect("first project creates");
        std::fs::create_dir_all(&second_project).expect("second project creates");
        harness
            .service
            .paths
            .set_current_project(&first_project)
            .expect("first project persists");

        let preview = harness
            .service
            .preview_agent_install(
                sample_draft(),
                vec![TargetSelection {
                    platform: AgentPlatform::Codex,
                    scope: DirectoryScope::Project,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect("project-scope preview succeeds");
        harness
            .service
            .paths
            .set_current_project(&second_project)
            .expect("second project persists");

        let error = harness
            .service
            .commit_agent_install(&preview.token)
            .expect_err("project change blocks the stale plan");

        assert_eq!(error.kind, AppErrorKind::PreviewInvalid);
        assert!(!first_project.join(".codex/agents/test-agent.toml").exists());
        assert!(!second_project
            .join(".codex/agents/test-agent.toml")
            .exists());
    }

    #[test]
    fn delete_preview_and_commit_remove_only_the_selected_platform_source() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let draft = sample_draft();
        let claude_path = harness.write_native_agent(&draft, AgentPlatform::Claude);
        let codex_path = harness.write_native_agent(&draft, AgentPlatform::Codex);
        let claude_bytes = std::fs::read(&claude_path).expect("Claude source reads");
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");
        let source = discovered_source(&scan, AgentPlatform::Codex);

        let preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("delete preview succeeds");

        assert_eq!(preview.source_id, source.source_id);
        assert_eq!(preview.platform, AgentPlatform::Codex);
        assert_eq!(preview.current_revision, source.revision);

        let result = harness
            .service
            .commit_agent_delete(&preview.token)
            .expect("delete commit succeeds");

        assert_eq!(result.platform, AgentPlatform::Codex);
        assert!(!codex_path.exists());
        assert_eq!(
            std::fs::read(&claude_path).expect("Claude source remains readable"),
            claude_bytes
        );
        assert!(harness.service.sources.get(&source.source_id.0).is_err());
        assert!(harness
            .service
            .scan_installed_agents(None)
            .expect("inventory refresh succeeds")
            .groups
            .iter()
            .flat_map(|group| &group.sources)
            .all(|candidate| candidate.platform != AgentPlatform::Codex));
    }

    #[test]
    fn verified_delete_survives_derived_metadata_cleanup_failure() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let path = harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");
        let source = discovered_source(&scan, AgentPlatform::Codex);
        harness
            .service
            .import_agent_for_editing(&source.source_id.0, &source.revision)
            .expect("source import metadata records");
        let path_hash = hash_path(&path).expect("target path hashes");
        let preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("delete preview succeeds");
        harness
            .service
            .database
            .make_imported_source_cleanup_fail()
            .expect("derived cleanup fault installs");

        harness
            .service
            .commit_agent_delete(&preview.token)
            .expect("derived cleanup failure does not reverse verified delete");
        assert!(!path.exists());
        assert!(harness.service.sources.get(&source.source_id.0).is_err());
        assert!(harness
            .service
            .database
            .imported_path_hashes()
            .expect("derived metadata remains readable")
            .contains(&path_hash));
    }

    #[test]
    fn delete_preview_accepts_a_registered_parse_invalid_source() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let root = harness
            .service
            .paths
            .root_path(AgentPlatform::Codex)
            .expect("Codex root resolves");
        std::fs::create_dir_all(&root).expect("Codex root creates");
        std::fs::write(root.join("broken.toml"), b"not = [valid")
            .expect("invalid native source writes");
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");
        let source = discovered_source(&scan, AgentPlatform::Codex);
        assert_eq!(source.parse_status, ParseStatus::Invalid);

        let preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("parse-invalid registered source can be previewed for deletion");

        assert_eq!(preview.source_id, source.source_id);
    }

    #[test]
    fn delete_preview_rejects_request_registry_and_current_revision_conflicts() {
        let request_temporary = tempdir().expect("temporary directory creates");
        let request_harness = TestHarness::new(&request_temporary);
        request_harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let request_scan = request_harness
            .service
            .scan_installed_agents(None)
            .expect("request inventory scans");
        let request_source = discovered_source(&request_scan, AgentPlatform::Codex);
        let request_error = request_harness
            .service
            .preview_agent_delete(
                &request_source.source_id.0,
                &SourceRevision("stale-request".to_owned()),
            )
            .expect_err("stale request revision is rejected");
        assert_eq!(request_error.kind, AppErrorKind::SourceChanged);

        let registry_temporary = tempdir().expect("temporary directory creates");
        let registry_harness = TestHarness::new(&registry_temporary);
        registry_harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let registry_scan = registry_harness
            .service
            .scan_installed_agents(None)
            .expect("registry inventory scans");
        let registry_source = discovered_source(&registry_scan, AgentPlatform::Codex);
        let registered = registry_harness
            .service
            .sources
            .get(&registry_source.source_id.0)
            .expect("registered source resolves");
        registry_harness.service.sources.replace_platforms(
            &[AgentPlatform::Codex],
            vec![RegisteredSource {
                revision: SourceRevision("stale-registry".to_owned()),
                ..registered
            }],
        );
        let registry_error = registry_harness
            .service
            .preview_agent_delete(&registry_source.source_id.0, &registry_source.revision)
            .expect_err("registry revision mismatch is rejected");
        assert_eq!(registry_error.kind, AppErrorKind::SourceChanged);

        let current_temporary = tempdir().expect("temporary directory creates");
        let current_harness = TestHarness::new(&current_temporary);
        let current_path =
            current_harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let current_scan = current_harness
            .service
            .scan_installed_agents(None)
            .expect("current inventory scans");
        let current_source = discovered_source(&current_scan, AgentPlatform::Codex);
        std::fs::write(&current_path, b"externally changed").expect("source changes externally");
        let current_error = current_harness
            .service
            .preview_agent_delete(&current_source.source_id.0, &current_source.revision)
            .expect_err("current revision mismatch is rejected");
        assert_eq!(current_error.kind, AppErrorKind::SourceChanged);
    }

    #[test]
    fn delete_commit_consumes_the_token_before_root_or_file_conflict_checks() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let path = harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scans");
        let source = discovered_source(&scan, AgentPlatform::Codex);
        let preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("delete preview succeeds");
        let override_root = temporary.path().join("override-codex");
        std::fs::create_dir_all(&override_root).expect("override root creates");
        harness
            .service
            .database
            .set_directory_override(AgentPlatform::Codex, &override_root, 2_000)
            .expect("root override changes");

        let error = harness
            .service
            .commit_agent_delete(&preview.token)
            .expect_err("root change blocks delete");
        let repeated = harness
            .service
            .commit_agent_delete(&preview.token)
            .expect_err("failed commit consumed the token");

        assert_eq!(error.kind, AppErrorKind::PreviewInvalid);
        assert_eq!(repeated.kind, AppErrorKind::PreviewInvalid);
        assert!(path.is_file());
    }

    #[test]
    fn delete_commit_rejects_a_revision_changed_after_preview() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let path = harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scans");
        let source = discovered_source(&scan, AgentPlatform::Codex);
        let preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("delete preview succeeds");
        let changed_bytes = b"externally changed after preview";
        std::fs::write(&path, changed_bytes).expect("source changes externally");

        let error = harness
            .service
            .commit_agent_delete(&preview.token)
            .expect_err("changed target blocks delete");
        let repeated = harness
            .service
            .commit_agent_delete(&preview.token)
            .expect_err("failed commit consumed the token");

        assert_eq!(error.kind, AppErrorKind::SourceChanged);
        assert_eq!(error.recovery, Some(RecoveryAction::Refresh));
        assert_eq!(repeated.kind, AppErrorKind::PreviewInvalid);
        assert_eq!(
            std::fs::read(&path).expect("changed target remains readable"),
            changed_bytes
        );
        assert!(harness.service.sources.get(&source.source_id.0).is_ok());
    }

    #[test]
    fn delete_commit_rejects_a_missing_or_symlink_replaced_target() {
        let missing_temporary = tempdir().expect("temporary directory creates");
        let missing_harness = TestHarness::new(&missing_temporary);
        let missing_path =
            missing_harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let missing_scan = missing_harness
            .service
            .scan_installed_agents(None)
            .expect("missing inventory scans");
        let missing_source = discovered_source(&missing_scan, AgentPlatform::Codex);
        let missing_preview = missing_harness
            .service
            .preview_agent_delete(&missing_source.source_id.0, &missing_source.revision)
            .expect("missing delete preview succeeds");
        std::fs::remove_file(&missing_path).expect("target moves externally");

        let missing_error = missing_harness
            .service
            .commit_agent_delete(&missing_preview.token)
            .expect_err("missing target blocks delete");
        assert_eq!(missing_error.kind, AppErrorKind::SourceChanged);

        let symlink_temporary = tempdir().expect("temporary directory creates");
        let symlink_harness = TestHarness::new(&symlink_temporary);
        let symlink_path =
            symlink_harness.write_native_agent(&sample_draft(), AgentPlatform::Codex);
        let symlink_scan = symlink_harness
            .service
            .scan_installed_agents(None)
            .expect("symlink inventory scans");
        let symlink_source = discovered_source(&symlink_scan, AgentPlatform::Codex);
        let symlink_preview = symlink_harness
            .service
            .preview_agent_delete(&symlink_source.source_id.0, &symlink_source.revision)
            .expect("symlink delete preview succeeds");
        let outside = symlink_temporary.path().join("outside.toml");
        std::fs::copy(&symlink_path, &outside).expect("outside source copies");
        std::fs::remove_file(&symlink_path).expect("original target removes");
        std::os::unix::fs::symlink(&outside, &symlink_path).expect("target symlink replaces");

        let symlink_error = symlink_harness
            .service
            .commit_agent_delete(&symlink_preview.token)
            .expect_err("symlink target blocks delete");
        assert_eq!(symlink_error.kind, AppErrorKind::UnsafePath);
        assert!(outside.is_file());
    }

    #[test]
    fn delete_commit_rejects_an_ancestor_symlink_replaced_after_preview() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let adapter = harness.service.adapters.get(AgentPlatform::Codex);
        let rendered = adapter
            .render(&sample_draft(), None)
            .expect("native agent renders");
        let root = harness
            .service
            .paths
            .root_path(AgentPlatform::Codex)
            .expect("Codex root resolves");
        let nested = root.join("nested");
        std::fs::create_dir_all(&nested).expect("nested root creates");
        let target = nested.join(rendered.file_name);
        std::fs::write(&target, &rendered.bytes).expect("nested target writes");
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scans");
        let source = discovered_source(&scan, AgentPlatform::Codex);
        let preview = harness
            .service
            .preview_agent_delete(&source.source_id.0, &source.revision)
            .expect("delete preview succeeds");
        let outside = temporary.path().join("outside-nested");
        std::fs::rename(&nested, &outside).expect("nested directory moves outside root");
        std::os::unix::fs::symlink(&outside, &nested)
            .expect("ancestor symlink replaces nested directory");

        let error = harness
            .service
            .commit_agent_delete(&preview.token)
            .expect_err("ancestor symlink blocks delete");

        assert_eq!(error.kind, AppErrorKind::UnsafePath);
        assert_eq!(error.recovery, Some(RecoveryAction::Refresh));
        assert_eq!(
            std::fs::read(outside.join(target.file_name().expect("target has name")))
                .expect("outside target remains readable"),
            rendered.bytes
        );
        assert!(harness.service.sources.get(&source.source_id.0).is_ok());
    }

    #[test]
    fn partial_inventory_scan_preserves_sources_from_other_platforms() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let draft = sample_draft();
        harness.write_native_agent(&draft, AgentPlatform::Claude);
        harness.write_native_agent(&draft, AgentPlatform::Codex);
        let initial = harness
            .service
            .scan_installed_agents(None)
            .expect("initial inventory scan succeeds");
        let codex = discovered_source(&initial, AgentPlatform::Codex);

        harness
            .service
            .scan_installed_agents(Some(vec![AgentPlatform::Claude]))
            .expect("partial inventory scan succeeds");
        let imported = harness
            .service
            .import_agent_for_editing(&codex.source_id.0, &codex.revision)
            .expect("Codex source remains registered");

        assert_eq!(imported.platform, AgentPlatform::Codex);
    }

    #[test]
    fn preview_rejects_an_imported_source_changed_on_disk() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let draft = sample_draft();
        let path = harness.write_native_agent(&draft, AgentPlatform::Claude);
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");
        let source = discovered_source(&scan, AgentPlatform::Claude);
        let imported = harness
            .service
            .import_agent_for_editing(&source.source_id.0, &source.revision)
            .expect("source imports");
        std::fs::write(&path, b"externally changed").expect("source changes externally");

        let error = harness
            .service
            .preview_agent_install(
                imported.draft,
                vec![TargetSelection {
                    platform: AgentPlatform::Claude,
                    scope: DirectoryScope::Personal,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect_err("changed source blocks preview");

        assert_eq!(error.kind, AppErrorKind::SourceChanged);
    }

    #[test]
    fn imported_drafts_can_only_target_their_source_platform() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let draft = sample_draft();
        harness.write_native_agent(&draft, AgentPlatform::Claude);
        let scan = harness
            .service
            .scan_installed_agents(None)
            .expect("inventory scan succeeds");
        let source = discovered_source(&scan, AgentPlatform::Claude);
        let imported = harness
            .service
            .import_agent_for_editing(&source.source_id.0, &source.revision)
            .expect("source imports");

        let error = harness
            .service
            .preview_agent_install(
                imported.draft,
                vec![TargetSelection {
                    platform: AgentPlatform::Codex,
                    scope: DirectoryScope::Personal,
                    conflict_action: ConflictAction::Fail,
                }],
            )
            .expect_err("cross-platform imported write is blocked");

        assert_eq!(error.kind, AppErrorKind::Validation);
    }

    #[test]
    fn inventory_refresh_tracks_native_file_additions_and_deletions() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        assert!(harness
            .service
            .scan_installed_agents(None)
            .expect("empty inventory scans")
            .groups
            .is_empty());

        let path = harness.write_native_agent(&sample_draft(), AgentPlatform::Cursor);
        let populated = harness
            .service
            .scan_installed_agents(None)
            .expect("populated inventory scans");
        assert_eq!(
            discovered_source(&populated, AgentPlatform::Cursor).logical_name,
            "test-agent"
        );

        std::fs::remove_file(path).expect("native source deletes");
        assert!(harness
            .service
            .scan_installed_agents(None)
            .expect("updated inventory scans")
            .groups
            .is_empty());
    }

    #[test]
    fn inventory_treats_cross_platform_variants_as_normal_and_same_platform_duplicates_as_conflict()
    {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let draft = sample_draft();
        let claude_path = harness.write_native_agent(&draft, AgentPlatform::Claude);
        harness.write_native_agent(&draft, AgentPlatform::Codex);

        let cross_platform = harness
            .service
            .scan_installed_agents(None)
            .expect("cross-platform inventory scans");
        let group = cross_platform
            .groups
            .iter()
            .find(|group| group.logical_name == "test-agent")
            .expect("logical agent group exists");
        assert!(!group.has_conflict);
        assert_eq!(group.sources.len(), 2);

        let duplicate_directory = claude_path
            .parent()
            .expect("Claude source has a parent")
            .join("nested");
        std::fs::create_dir_all(&duplicate_directory).expect("nested directory creates");
        std::fs::copy(&claude_path, duplicate_directory.join("duplicate.md"))
            .expect("duplicate Claude source copies");
        let duplicated = harness
            .service
            .scan_installed_agents(None)
            .expect("duplicate inventory scans");
        let group = duplicated
            .groups
            .iter()
            .find(|group| group.logical_name == "test-agent")
            .expect("logical agent group exists");

        assert!(group.has_conflict);
        assert_eq!(
            group
                .sources
                .iter()
                .filter(|source| source.platform == AgentPlatform::Claude)
                .count(),
            2
        );
    }

    #[test]
    fn three_platform_preview_commit_and_inventory_round_trip() {
        let temporary = tempdir().expect("temporary directory creates");
        let harness = TestHarness::new(&temporary);
        let targets = AgentPlatform::ALL
            .into_iter()
            .map(|platform| TargetSelection {
                platform,
                scope: DirectoryScope::Personal,
                conflict_action: ConflictAction::Fail,
            })
            .collect();

        let preview = harness
            .service
            .preview_agent_install(sample_draft(), targets)
            .expect("three-platform preview succeeds");
        assert_eq!(preview.targets.len(), 3);
        assert!(preview
            .targets
            .iter()
            .all(|target| target.will_create_directory && !target.conflict_detected));

        let result = harness
            .service
            .commit_agent_install(&preview.token)
            .expect("three-platform batch commits");
        assert_eq!(result.targets.len(), 3);
        assert!(result
            .targets
            .iter()
            .all(|target| target.status == CommitTargetStatus::Committed));

        let inventory = harness
            .service
            .scan_installed_agents(None)
            .expect("committed inventory scans");
        let group = inventory
            .groups
            .iter()
            .find(|group| group.logical_name == "test-agent")
            .expect("installed logical agent is grouped");
        assert_eq!(group.sources.len(), 3);
        assert!(!group.has_conflict);
    }
}
