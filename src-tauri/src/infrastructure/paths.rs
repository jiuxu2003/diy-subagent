use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    domain::{
        agents::{
            AgentPlatform, DirectoryAvailability, DirectoryScope, DirectorySource,
            PlatformDirectory,
        },
        ports::Clock,
    },
    error::{AppError, AppErrorKind},
    infrastructure::{database::Database, filesystem::ensure_safe_root},
};

/// Project-scoped agent directories are limited to Codex for now; the scope
/// model itself is platform-agnostic (see ADR-0001).
const PROJECT_SCOPE_PLATFORMS: [AgentPlatform; 1] = [AgentPlatform::Codex];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectContext {
    pub current_project_root: Option<PathBuf>,
    pub recent_project_roots: Vec<PathBuf>,
}

pub struct PlatformPathResolver {
    home_dir: PathBuf,
    database: Arc<Database>,
    clock: Arc<dyn Clock>,
}

impl PlatformPathResolver {
    pub fn new(home_dir: PathBuf, database: Arc<Database>, clock: Arc<dyn Clock>) -> Self {
        Self {
            home_dir,
            database,
            clock,
        }
    }

    pub fn resolve_all(&self) -> Result<Vec<PlatformDirectory>, AppError> {
        let mut directories = Vec::new();
        for platform in AgentPlatform::ALL {
            directories.push(self.resolve(platform)?);
            if self.project_scope_available(platform)? {
                directories.push(self.resolve_scoped(platform, DirectoryScope::Project)?);
            }
        }
        Ok(directories)
    }

    pub fn resolve(&self, platform: AgentPlatform) -> Result<PlatformDirectory, AppError> {
        self.resolve_scoped(platform, DirectoryScope::Personal)
    }

    pub fn resolve_scoped(
        &self,
        platform: AgentPlatform,
        scope: DirectoryScope,
    ) -> Result<PlatformDirectory, AppError> {
        let (path, source) = match scope {
            DirectoryScope::Personal => match self.database.directory_override(platform)? {
                Some(path) => (path, DirectorySource::UserOverride),
                None => (
                    self.home_dir.join(platform.default_relative_root()),
                    DirectorySource::Default,
                ),
            },
            DirectoryScope::Project => (
                self.project_agents_root(platform)?,
                DirectorySource::Project,
            ),
        };
        Ok(self.describe(platform, scope, path, source))
    }

    pub fn root_path(&self, platform: AgentPlatform) -> Result<PathBuf, AppError> {
        self.root_path_scoped(platform, DirectoryScope::Personal)
    }

    pub fn root_path_scoped(
        &self,
        platform: AgentPlatform,
        scope: DirectoryScope,
    ) -> Result<PathBuf, AppError> {
        match scope {
            DirectoryScope::Personal => {
                let override_path = self.database.directory_override(platform)?;
                Ok(override_path
                    .unwrap_or_else(|| self.home_dir.join(platform.default_relative_root())))
            }
            DirectoryScope::Project => self.project_agents_root(platform),
        }
    }

    /// Every currently resolvable `(scope, root)` pair for a platform. The
    /// project root only appears when the platform supports project scope
    /// and a current project is selected.
    pub fn scoped_roots(
        &self,
        platform: AgentPlatform,
    ) -> Result<Vec<(DirectoryScope, PathBuf)>, AppError> {
        let mut roots = vec![(DirectoryScope::Personal, self.root_path(platform)?)];
        if self.project_scope_available(platform)? {
            roots.push((DirectoryScope::Project, self.project_agents_root(platform)?));
        }
        Ok(roots)
    }

    /// Resolves which scoped root owns `path`. When both roots are ancestors
    /// (e.g. an override pointing inside the project), the longer, more
    /// specific root wins. Falls back to the personal root so downstream
    /// containment checks fail with their existing errors.
    pub fn owning_scoped_root(
        &self,
        platform: AgentPlatform,
        path: &Path,
    ) -> Result<(DirectoryScope, PathBuf), AppError> {
        let roots = self.scoped_roots(platform)?;
        let owner = roots
            .iter()
            .filter(|(_, root)| path.starts_with(root))
            .max_by_key(|(_, root)| root.as_os_str().len())
            .cloned();
        match owner {
            Some(found) => Ok(found),
            None => Ok(roots
                .into_iter()
                .next()
                .unwrap_or((DirectoryScope::Personal, PathBuf::new()))),
        }
    }

    pub fn set_override(
        &self,
        platform: AgentPlatform,
        path: &Path,
    ) -> Result<PlatformDirectory, AppError> {
        ensure_safe_root(path)?;
        if !path.exists() {
            return Err(AppError::new(
                AppErrorKind::PathMissing,
                "只能选择当前存在的目录；缺失默认目录会在安装确认后创建。",
            ));
        }
        self.database
            .set_directory_override(platform, path, self.clock.now_ms())?;
        self.resolve(platform)
    }

    pub fn reset(&self, platform: AgentPlatform) -> Result<PlatformDirectory, AppError> {
        self.database
            .reset_directory_override(platform, self.clock.now_ms())?;
        self.resolve(platform)
    }

    pub fn project_context(&self) -> Result<ProjectContext, AppError> {
        Ok(ProjectContext {
            current_project_root: self.database.current_project_root()?,
            recent_project_roots: self.database.recent_project_roots()?,
        })
    }

    pub fn set_current_project(&self, path: &Path) -> Result<ProjectContext, AppError> {
        ensure_safe_root(path)?;
        if !path.is_dir() {
            return Err(AppError::new(
                AppErrorKind::PathMissing,
                "只能选择当前存在的项目目录。",
            ));
        }
        self.database
            .set_current_project_root(path, self.clock.now_ms())?;
        self.project_context()
    }

    pub fn clear_current_project(&self) -> Result<ProjectContext, AppError> {
        self.database.clear_current_project_root()?;
        self.project_context()
    }

    pub fn home_dir(&self) -> &Path {
        &self.home_dir
    }

    /// A display label that never leaks an unrelated absolute path: home-
    /// relative paths render as `~/…`, current-project paths render as
    /// `<项目目录名>/…`, anything else degrades to the file name.
    pub fn path_label(&self, path: &Path) -> String {
        if let Ok(relative) = path.strip_prefix(&self.home_dir) {
            return PathBuf::from("~")
                .join(relative)
                .to_string_lossy()
                .into_owned();
        }
        if let Ok(Some(project_root)) = self.database.current_project_root() {
            if let Ok(relative) = path.strip_prefix(&project_root) {
                let project_name = project_root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "<project>".to_owned());
                return PathBuf::from(project_name)
                    .join(relative)
                    .to_string_lossy()
                    .into_owned();
            }
        }
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<configured-directory>".to_owned())
    }

    fn project_scope_available(&self, platform: AgentPlatform) -> Result<bool, AppError> {
        Ok(PROJECT_SCOPE_PLATFORMS.contains(&platform)
            && self.database.current_project_root()?.is_some())
    }

    fn project_agents_root(&self, platform: AgentPlatform) -> Result<PathBuf, AppError> {
        if !PROJECT_SCOPE_PLATFORMS.contains(&platform) {
            return Err(AppError::new(
                AppErrorKind::Validation,
                "该平台暂不支持项目作用域。",
            ));
        }
        let project_root = self.database.current_project_root()?.ok_or_else(|| {
            AppError::new(
                AppErrorKind::Validation,
                "尚未选择当前项目，请先在设置中选择项目目录。",
            )
        })?;
        Ok(project_root.join(platform.default_relative_root()))
    }

    fn describe(
        &self,
        platform: AgentPlatform,
        scope: DirectoryScope,
        path: PathBuf,
        source: DirectorySource,
    ) -> PlatformDirectory {
        let (availability, can_read, can_write) = if !path.exists() {
            (DirectoryAvailability::Missing, false, false)
        } else {
            match std::fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                    (DirectoryAvailability::InvalidOverride, false, false)
                }
                Ok(metadata) => {
                    let can_read = std::fs::read_dir(&path).is_ok();
                    let mode = metadata.permissions().mode();
                    let can_write = mode & 0o222 != 0;
                    let availability = if can_read {
                        DirectoryAvailability::Ready
                    } else {
                        DirectoryAvailability::PermissionDenied
                    };
                    (availability, can_read, can_write)
                }
                Err(_) => (DirectoryAvailability::PermissionDenied, false, false),
            }
        };

        // Personal scope: detection is always based on the default platform
        // root (e.g. `~/.claude`); a user override only changes where agent
        // files are written, not whether the platform is installed. Project
        // scope: detection means the project carries the platform directory
        // (e.g. `<project>/.codex`).
        let platform_detected = match scope {
            DirectoryScope::Personal => self
                .home_dir
                .join(platform.default_platform_root())
                .is_dir(),
            DirectoryScope::Project => path
                .parent()
                .is_some_and(|platform_root| platform_root.is_dir()),
        };

        PlatformDirectory {
            platform,
            scope,
            absolute_path: path.to_string_lossy().into_owned(),
            source,
            availability,
            platform_detected,
            can_read,
            can_write,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tempfile::TempDir;

    use super::PlatformPathResolver;
    use crate::{
        domain::{
            agents::{AgentPlatform, DirectoryAvailability, DirectoryScope, DirectorySource},
            ports::SystemClock,
        },
        infrastructure::database::Database,
    };

    fn resolver(home: &TempDir) -> PlatformPathResolver {
        let database = Arc::new(Database::in_memory().expect("database initializes"));
        PlatformPathResolver::new(home.path().to_path_buf(), database, Arc::new(SystemClock))
    }

    #[test]
    fn missing_default_directory_is_a_normal_state() {
        let home = TempDir::new().expect("temporary home");
        let resolver = resolver(&home);

        let directory = resolver
            .resolve(AgentPlatform::Claude)
            .expect("directory resolves");

        assert_eq!(directory.availability, DirectoryAvailability::Missing);
        assert!(!directory.platform_detected);
    }

    #[test]
    fn platform_root_without_agents_subdirectory_is_detected() {
        let home = TempDir::new().expect("temporary home");
        std::fs::create_dir(home.path().join(".claude")).expect("platform root created");
        let resolver = resolver(&home);

        let directory = resolver
            .resolve(AgentPlatform::Claude)
            .expect("directory resolves");

        assert_eq!(directory.availability, DirectoryAvailability::Missing);
        assert!(directory.platform_detected);
    }

    #[test]
    fn override_keeps_detection_bound_to_default_platform_root() {
        let home = TempDir::new().expect("temporary home");
        let override_dir = TempDir::new().expect("override directory");
        let resolver = resolver(&home);

        let directory = resolver
            .set_override(AgentPlatform::Codex, override_dir.path())
            .expect("override applies");

        // The override directory exists, but `~/.codex` does not, so the
        // platform itself is still reported as not detected.
        assert_eq!(directory.availability, DirectoryAvailability::Ready);
        assert!(!directory.platform_detected);
    }

    #[test]
    fn project_scope_requires_a_current_project() {
        let home = TempDir::new().expect("temporary home");
        let resolver = resolver(&home);

        let error = resolver
            .root_path_scoped(AgentPlatform::Codex, DirectoryScope::Project)
            .expect_err("project scope without a project is rejected");

        assert_eq!(error.kind, crate::error::AppErrorKind::Validation);
        assert_eq!(
            resolver
                .scoped_roots(AgentPlatform::Codex)
                .expect("personal root resolves")
                .len(),
            1
        );
    }

    #[test]
    fn selecting_a_project_adds_the_codex_project_directory() {
        let home = TempDir::new().expect("temporary home");
        let project = TempDir::new().expect("project root");
        let resolver = resolver(&home);

        resolver
            .set_current_project(project.path())
            .expect("current project persists");

        let directories = resolver.resolve_all().expect("directories resolve");
        let project_directory = directories
            .iter()
            .find(|directory| directory.scope == DirectoryScope::Project)
            .expect("Codex project directory is listed");
        assert_eq!(project_directory.platform, AgentPlatform::Codex);
        assert_eq!(project_directory.source, DirectorySource::Project);
        assert_eq!(
            project_directory.absolute_path,
            project
                .path()
                .join(".codex/agents")
                .to_string_lossy()
                .into_owned()
        );
        // Only Codex gains a project scope for now.
        assert_eq!(
            directories
                .iter()
                .filter(|directory| directory.scope == DirectoryScope::Project)
                .count(),
            1
        );

        resolver.clear_current_project().expect("project clears");
        assert_eq!(
            resolver
                .resolve_all()
                .expect("directories resolve")
                .iter()
                .filter(|directory| directory.scope == DirectoryScope::Project)
                .count(),
            0
        );
    }

    #[test]
    fn owning_scoped_root_prefers_the_containing_root() {
        let home = TempDir::new().expect("temporary home");
        let project = TempDir::new().expect("project root");
        let resolver = resolver(&home);
        resolver
            .set_current_project(project.path())
            .expect("current project persists");

        let project_target = project.path().join(".codex/agents/agent.toml");
        let (scope, root) = resolver
            .owning_scoped_root(AgentPlatform::Codex, &project_target)
            .expect("owning root resolves");
        assert_eq!(scope, DirectoryScope::Project);
        assert_eq!(root, project.path().join(".codex/agents"));

        let personal_target = home.path().join(".codex/agents/agent.toml");
        let (scope, _) = resolver
            .owning_scoped_root(AgentPlatform::Codex, &personal_target)
            .expect("owning root resolves");
        assert_eq!(scope, DirectoryScope::Personal);
    }

    #[test]
    fn path_labels_never_leak_foreign_absolute_paths() {
        let home = TempDir::new().expect("temporary home");
        let project = TempDir::new().expect("project root");
        let resolver = resolver(&home);
        resolver
            .set_current_project(project.path())
            .expect("current project persists");
        let project_name = project
            .path()
            .file_name()
            .expect("project has a name")
            .to_string_lossy()
            .into_owned();

        assert_eq!(
            resolver.path_label(&home.path().join(".codex/agents/a.toml")),
            "~/.codex/agents/a.toml"
        );
        assert_eq!(
            resolver.path_label(&project.path().join(".codex/agents/a.toml")),
            format!("{project_name}/.codex/agents/a.toml")
        );
        assert_eq!(
            resolver.path_label(std::path::Path::new("/somewhere/else/b.toml")),
            "b.toml"
        );
    }
}
