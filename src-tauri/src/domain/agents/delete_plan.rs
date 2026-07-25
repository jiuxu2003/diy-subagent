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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAgentResult {
    pub operation_id: String,
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub target_path_label: String,
}
