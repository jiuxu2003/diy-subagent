use serde::{Deserialize, Serialize};

use super::{AgentPlatform, SourceId, SourceRevision};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeletePlanToken(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAgentPreview {
    pub token: DeletePlanToken,
    pub expires_at_ms: i64,
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub target_path_label: String,
    pub current_revision: SourceRevision,
    pub will_create_backup: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeleteAgentWarning {
    RecoveryMetadataIncomplete,
    DerivedMetadataCleanupFailed,
    BackupRetentionCleanupFailed,
}

impl DeleteAgentWarning {
    pub const fn sort_key(self) -> u8 {
        match self {
            Self::RecoveryMetadataIncomplete => 0,
            Self::DerivedMetadataCleanupFailed => 1,
            Self::BackupRetentionCleanupFailed => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAgentResult {
    pub operation_id: String,
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub target_path_label: String,
    pub backup_id: String,
    pub recovery_id: String,
    pub warnings: Vec<DeleteAgentWarning>,
}
