use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, AppErrorKind};

pub fn ensure_safe_root(path: &Path) -> Result<(), AppError> {
    if !path.is_absolute() {
        return Err(AppError::new(
            AppErrorKind::UnsafePath,
            "平台目录必须是绝对路径。",
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err(AppError::new(
            AppErrorKind::UnsafePath,
            "平台目录不能包含 `.` 或 `..` 路径段。",
        ));
    }
    if path.exists() {
        let metadata = std::fs::symlink_metadata(path).map_err(|source| {
            AppError::new(AppErrorKind::PermissionDenied, "无法检查平台目录。").with_source(source)
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "所选平台路径不是安全的真实目录。",
            ));
        }
    }
    Ok(())
}

/// Resolves a currently existing regular file below an adapter-owned root.
///
/// This rejects symlinks in every component below the configured root and
/// verifies canonical containment. It detects static path escapes and normal
/// external replacements, but path-based deletion cannot eliminate a
/// same-user nanosecond TOCTOU race after the final check.
pub fn resolve_existing_regular_file(root: &Path, target: &Path) -> Result<PathBuf, AppError> {
    ensure_safe_root(root)?;
    if !root.exists() {
        return Err(AppError::new(
            AppErrorKind::PathMissing,
            "平台目录已不存在。",
        ));
    }
    if !target.is_absolute() {
        return Err(AppError::new(
            AppErrorKind::UnsafePath,
            "目标文件必须使用后端解析的绝对路径。",
        ));
    }
    let relative = target.strip_prefix(root).map_err(|_| {
        AppError::new(
            AppErrorKind::UnsafePath,
            "目标文件不在适配器控制的根目录内。",
        )
    })?;
    if relative.as_os_str().is_empty() {
        return Err(AppError::new(
            AppErrorKind::UnsafePath,
            "平台目录本身不能作为文件目标。",
        ));
    }

    let components = relative.components().collect::<Vec<_>>();
    let mut current = root.to_path_buf();
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(value) = component else {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "目标文件包含不安全的路径段。",
            ));
        };
        current.push(value);
        let metadata = std::fs::symlink_metadata(&current)
            .map_err(|source| map_path_inspection_error(source, "无法检查目标文件路径。"))?;
        if metadata.file_type().is_symlink() {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "目标文件路径包含符号链接，已阻止操作。",
            ));
        }
        let is_target = index + 1 == components.len();
        if (is_target && !metadata.is_file()) || (!is_target && !metadata.is_dir()) {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "目标路径不是根目录内的普通文件。",
            ));
        }
    }

    let canonical_root = std::fs::canonicalize(root)
        .map_err(|source| map_path_inspection_error(source, "无法解析平台目录的真实路径。"))?;
    let canonical_target = std::fs::canonicalize(target)
        .map_err(|source| map_path_inspection_error(source, "无法解析目标文件的真实路径。"))?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err(AppError::new(
            AppErrorKind::UnsafePath,
            "目标文件的真实路径已逃离平台目录。",
        ));
    }
    Ok(canonical_target)
}

pub fn ensure_safe_file_parent(root: &Path, target: &Path) -> Result<(), AppError> {
    ensure_safe_root(root)?;
    if !root.exists() {
        return Err(AppError::new(
            AppErrorKind::PathMissing,
            "平台目录已不存在。",
        ));
    }
    let relative = target.strip_prefix(root).map_err(|_| {
        AppError::new(
            AppErrorKind::UnsafePath,
            "待恢复文件不在适配器控制的根目录内。",
        )
    })?;
    let parent = relative
        .parent()
        .ok_or_else(|| AppError::new(AppErrorKind::UnsafePath, "待恢复文件缺少安全的父目录。"))?;
    let mut current = root.to_path_buf();
    for component in parent.components() {
        let Component::Normal(value) = component else {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "待恢复文件包含不安全的路径段。",
            ));
        };
        current.push(value);
        let metadata = std::fs::symlink_metadata(&current)
            .map_err(|source| map_path_inspection_error(source, "无法检查待恢复文件的父目录。"))?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "待恢复文件的父目录不是安全的真实目录。",
            ));
        }
    }
    let canonical_root = std::fs::canonicalize(root)
        .map_err(|source| map_path_inspection_error(source, "无法解析平台目录的真实路径。"))?;
    let canonical_parent = std::fs::canonicalize(
        target
            .parent()
            .ok_or_else(|| AppError::new(AppErrorKind::UnsafePath, "待恢复文件缺少父目录。"))?,
    )
    .map_err(|source| map_path_inspection_error(source, "无法解析待恢复文件的父目录。"))?;
    if !canonical_parent.starts_with(canonical_root) {
        return Err(AppError::new(
            AppErrorKind::UnsafePath,
            "待恢复文件的父目录已逃离平台目录。",
        ));
    }
    match std::fs::symlink_metadata(target) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(AppError::new(
                    AppErrorKind::UnsafePath,
                    "待恢复目标不是安全的普通文件位置。",
                ));
            }
        }
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) if source.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(
                AppError::new(AppErrorKind::PermissionDenied, "无法检查待恢复目标。")
                    .with_source(source),
            );
        }
        Err(source) => {
            return Err(AppError::new(
                AppErrorKind::UnsafePath,
                "无法确认待恢复目标是安全文件位置。",
            )
            .with_source(source));
        }
    }
    Ok(())
}

pub fn safe_path_label(path: &Path, home: &Path) -> String {
    if let Ok(relative) = path.strip_prefix(home) {
        return PathBuf::from("~")
            .join(relative)
            .to_string_lossy()
            .into_owned();
    }
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "<configured-directory>".to_owned())
}

fn map_path_inspection_error(source: std::io::Error, message: &str) -> AppError {
    match source.kind() {
        std::io::ErrorKind::NotFound => {
            AppError::new(AppErrorKind::PathMissing, message).with_source(source)
        }
        std::io::ErrorKind::PermissionDenied => {
            AppError::new(AppErrorKind::PermissionDenied, message).with_source(source)
        }
        _ => AppError::new(AppErrorKind::UnsafePath, message).with_source(source),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn resolves_a_regular_file_inside_the_root() {
        let temporary = tempdir().expect("temporary directory creates");
        let root = temporary.path().join("agents");
        let target = root.join("nested/agent.toml");
        std::fs::create_dir_all(target.parent().expect("target has parent"))
            .expect("target parent creates");
        std::fs::write(&target, b"name = 'agent'").expect("target writes");

        let resolved =
            resolve_existing_regular_file(&root, &target).expect("regular target resolves safely");

        assert_eq!(
            resolved,
            std::fs::canonicalize(target).expect("target canonicalizes")
        );
    }

    #[test]
    fn rejects_a_target_outside_the_root() {
        let temporary = tempdir().expect("temporary directory creates");
        let root = temporary.path().join("agents");
        let target = temporary.path().join("outside.toml");
        std::fs::create_dir_all(&root).expect("root creates");
        std::fs::write(&target, b"outside").expect("outside target writes");

        let error =
            resolve_existing_regular_file(&root, &target).expect_err("outside target is rejected");

        assert_eq!(error.kind, AppErrorKind::UnsafePath);
    }

    #[test]
    fn rejects_a_symlink_target() {
        let temporary = tempdir().expect("temporary directory creates");
        let root = temporary.path().join("agents");
        let real = temporary.path().join("real.toml");
        let target = root.join("agent.toml");
        std::fs::create_dir_all(&root).expect("root creates");
        std::fs::write(&real, b"real").expect("real target writes");
        symlink(&real, &target).expect("target symlink creates");

        let error =
            resolve_existing_regular_file(&root, &target).expect_err("symlink target is rejected");

        assert_eq!(error.kind, AppErrorKind::UnsafePath);
    }

    #[test]
    fn rejects_an_ancestor_symlink_escape() {
        let temporary = tempdir().expect("temporary directory creates");
        let root = temporary.path().join("agents");
        let outside = temporary.path().join("outside");
        std::fs::create_dir_all(&root).expect("root creates");
        std::fs::create_dir_all(&outside).expect("outside directory creates");
        std::fs::write(outside.join("agent.toml"), b"outside").expect("outside target writes");
        symlink(&outside, root.join("nested")).expect("ancestor symlink creates");

        let error = resolve_existing_regular_file(&root, &root.join("nested/agent.toml"))
            .expect_err("ancestor symlink escape is rejected");

        assert_eq!(error.kind, AppErrorKind::UnsafePath);
    }

    #[test]
    fn reports_a_missing_or_moved_target() {
        let temporary = tempdir().expect("temporary directory creates");
        let root = temporary.path().join("agents");
        std::fs::create_dir_all(&root).expect("root creates");

        let error = resolve_existing_regular_file(&root, &root.join("missing.toml"))
            .expect_err("missing target is rejected");

        assert_eq!(error.kind, AppErrorKind::PathMissing);
    }
}
