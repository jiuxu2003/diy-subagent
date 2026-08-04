use serde::{Deserialize, Serialize};

use super::AgentPlatform;

/// Which agents root a directory, source, or install target belongs to.
/// `Personal` is the per-user root (default path or user override);
/// `Project` is derived from the currently selected project root and is
/// only available for platforms that support project-scoped agents.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum DirectoryScope {
    #[default]
    Personal,
    Project,
}

impl DirectoryScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Project => "project",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DirectorySource {
    UserOverride,
    Default,
    /// Derived from the current project root; never user-overridable.
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DirectoryAvailability {
    Ready,
    Missing,
    PermissionDenied,
    InvalidOverride,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformDirectory {
    pub platform: AgentPlatform,
    pub scope: DirectoryScope,
    pub absolute_path: String,
    pub source: DirectorySource,
    pub availability: DirectoryAvailability,
    /// True when the platform root directory (e.g. `~/.claude`) exists,
    /// regardless of whether the agents subdirectory has been created.
    pub platform_detected: bool,
    pub can_read: bool,
    pub can_write: bool,
}
