use std::{collections::BTreeSet, str::FromStr};

use toml_edit::DocumentMut;

use super::{
    AgentDraft, AgentPlatform, CodexOverride, PlatformOverride, ValidationIssue, ValidationSeverity,
};

pub fn validate_logical_name(name: &str) -> Result<(), ValidationIssue> {
    let bytes = name.as_bytes();
    let is_separator = |byte: u8| byte == b'-' || byte == b'_';
    let has_valid_length = (2..=64).contains(&bytes.len());
    let starts_with_letter = bytes.first().is_some_and(u8::is_ascii_lowercase);
    let contains_only_supported_characters = bytes
        .iter()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || is_separator(*byte));
    let has_valid_separators = !bytes.last().is_some_and(|byte| is_separator(*byte))
        && !bytes
            .windows(2)
            .any(|window| is_separator(window[0]) && is_separator(window[1]));

    if has_valid_length
        && starts_with_letter
        && contains_only_supported_characters
        && has_valid_separators
    {
        return Ok(());
    }

    Err(issue(
        "agent.invalid_name",
        "logicalName",
        Some("name"),
        "名称必须为 2–64 个小写字母、数字、连字符或下划线，以字母开头，分隔符不能连续或收尾。",
    ))
}

/// Built-in Codex agents; a same-named custom agent is legal but shadows the
/// built-in (custom takes precedence), so we surface a warning instead of an
/// error.
pub const CODEX_BUILTIN_AGENT_NAMES: [&str; 3] = ["default", "worker", "explorer"];

pub fn validate_agent_draft(draft: &AgentDraft) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();

    if let Err(issue) = validate_logical_name(draft.logical_name.trim()) {
        issues.push(issue);
    }

    let trimmed_name = draft.logical_name.trim();
    if draft.platform_overrides.contains_key(&AgentPlatform::Codex)
        && CODEX_BUILTIN_AGENT_NAMES.contains(&trimmed_name)
    {
        issues.push(warning(
            "agent.codex_builtin_shadowed",
            "logicalName",
            Some("name"),
            &format!(
                "「{trimmed_name}」是 Codex 内置 agent，同名安装后会遮蔽内置行为（自定义优先）。"
            ),
        ));
    }

    require_text(
        &mut issues,
        "description",
        Some("description"),
        &draft.description,
        "请填写用于自动委派判断的描述。",
    );
    require_text(
        &mut issues,
        "developerInstructions",
        Some("developer_instructions"),
        &draft.developer_instructions,
        "请填写这个 subagent 需要遵循的指令。",
    );

    let mut seen_platforms = BTreeSet::new();
    for (platform, platform_override) in &draft.platform_overrides {
        if platform_override.platform() != *platform {
            issues.push(issue(
                "agent.platform_override_mismatch",
                &format!("platformOverrides.{}", platform.as_str()),
                None,
                "平台覆盖的键和值不一致。",
            ));
        }
        if !seen_platforms.insert(*platform) {
            issues.push(issue(
                "agent.duplicate_platform_override",
                "platformOverrides",
                None,
                "同一平台只能配置一次覆盖。",
            ));
        }
        validate_platform_override(*platform, platform_override, &mut issues);
    }

    issues
}

fn validate_platform_override(
    platform: AgentPlatform,
    platform_override: &PlatformOverride,
    issues: &mut Vec<ValidationIssue>,
) {
    match platform_override {
        PlatformOverride::Claude(value) => {
            validate_unique_non_empty(issues, "platformOverrides.claude.tools", &value.tools);
            validate_unique_non_empty(
                issues,
                "platformOverrides.claude.disallowedTools",
                &value.disallowed_tools,
            );
            if value
                .tools
                .iter()
                .any(|tool| value.disallowed_tools.contains(tool))
            {
                issues.push(issue(
                    "agent.conflicting_tool_policy",
                    "platformOverrides.claude",
                    Some("tools/disallowedTools"),
                    "同一个 Claude 工具不能同时出现在允许和禁止列表。",
                ));
            }
        }
        PlatformOverride::Codex(value) => {
            validate_unique_non_empty(
                issues,
                "platformOverrides.codex.nicknameCandidates",
                &value.nickname_candidates,
            );
            validate_nickname_character_set(issues, &value.nickname_candidates);
            validate_codex_extra_toml(issues, value.extra_toml.as_deref());
        }
        PlatformOverride::Cursor(_) => {}
    }

    if platform_override.platform() != platform {
        issues.push(issue(
            "agent.platform_override_mismatch",
            &format!("platformOverrides.{}", platform.as_str()),
            None,
            "平台覆盖类型不匹配。",
        ));
    }
}

/// Codex nicknames may only use ASCII letters, digits, spaces, hyphens, and
/// underscores; empty items are already reported by the uniqueness check.
fn validate_nickname_character_set(issues: &mut Vec<ValidationIssue>, nicknames: &[String]) {
    let is_supported =
        |byte: u8| byte.is_ascii_alphanumeric() || byte == b' ' || byte == b'-' || byte == b'_';
    for nickname in nicknames {
        let normalized = nickname.trim();
        if !normalized.is_empty() && !normalized.bytes().all(is_supported) {
            issues.push(issue(
                "agent.invalid_nickname",
                "platformOverrides.codex.nicknameCandidates",
                Some("nickname_candidates"),
                "昵称只能使用 ASCII 字母、数字、空格、连字符和下划线。",
            ));
        }
    }
}

fn validate_codex_extra_toml(issues: &mut Vec<ValidationIssue>, extra_toml: Option<&str>) {
    let Some(extra) = extra_toml.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    let document = match DocumentMut::from_str(extra) {
        Ok(document) => document,
        Err(_) => {
            issues.push(issue(
                "agent.invalid_extra_toml",
                "platformOverrides.codex.extraToml",
                None,
                "附加 TOML 无法解析，请检查语法。",
            ));
            return;
        }
    };
    for (key, _) in document.iter() {
        if CodexOverride::RESERVED_TOP_LEVEL_KEYS.contains(&key) {
            issues.push(issue(
                "agent.reserved_extra_toml_key",
                "platformOverrides.codex.extraToml",
                Some(key),
                "附加 TOML 不能覆盖名称、描述、指令等基础字段。",
            ));
        }
    }
}

fn require_text(
    issues: &mut Vec<ValidationIssue>,
    field: &str,
    native_field: Option<&str>,
    value: &str,
    message: &str,
) {
    if value.trim().is_empty() {
        issues.push(issue("agent.required_field", field, native_field, message));
    }
}

fn validate_unique_non_empty(issues: &mut Vec<ValidationIssue>, field: &str, values: &[String]) {
    let mut seen = BTreeSet::new();
    for value in values {
        let normalized = value.trim();
        if normalized.is_empty() {
            issues.push(issue(
                "agent.invalid_list_item",
                field,
                None,
                "列表项不能为空。",
            ));
        } else if !seen.insert(normalized.to_owned()) {
            issues.push(issue(
                "agent.duplicate_list_item",
                field,
                None,
                "列表项不能重复。",
            ));
        }
    }
}

fn issue(code: &str, field: &str, native_field: Option<&str>, message: &str) -> ValidationIssue {
    ValidationIssue {
        code: code.to_owned(),
        field: field.to_owned(),
        native_field: native_field.map(str::to_owned),
        message: message.to_owned(),
        severity: ValidationSeverity::Error,
    }
}

fn warning(code: &str, field: &str, native_field: Option<&str>, message: &str) -> ValidationIssue {
    ValidationIssue {
        severity: ValidationSeverity::Warning,
        ..issue(code, field, native_field, message)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{validate_agent_draft, validate_logical_name};
    use crate::domain::agents::{
        AgentDraft, AgentPlatform, ClaudeOverride, CodexOverride, DraftProvenance,
        PlatformOverride, ValidationSeverity,
    };

    fn draft_with_codex_override(codex: CodexOverride) -> AgentDraft {
        AgentDraft {
            logical_name: "pr_explorer".to_owned(),
            description: "Read-only codebase explorer.".to_owned(),
            developer_instructions: "Stay in exploration mode.".to_owned(),
            platform_overrides: BTreeMap::from([(
                AgentPlatform::Codex,
                PlatformOverride::Codex(codex),
            )]),
            provenance: DraftProvenance::BuiltinTemplate {
                template_id: "pr_explorer".to_owned(),
                template_version: "1.0.0".to_owned(),
            },
        }
    }

    #[test]
    fn validates_cross_platform_safe_names() {
        assert!(validate_logical_name("root-cause-debugger").is_ok());
        assert!(validate_logical_name("pr_explorer").is_ok());
        assert!(validate_logical_name("A Bad Name").is_err());
        assert!(validate_logical_name("bad--name").is_err());
        assert!(validate_logical_name("bad__name").is_err());
        assert!(validate_logical_name("bad-_name").is_err());
        assert!(validate_logical_name("bad-").is_err());
        assert!(validate_logical_name("bad_").is_err());
        assert!(validate_logical_name("_bad").is_err());
    }

    #[test]
    fn a_draft_with_the_three_required_fields_passes() {
        let draft = draft_with_codex_override(CodexOverride::default());
        assert!(validate_agent_draft(&draft).is_empty());
    }

    #[test]
    fn missing_required_fields_are_reported_together() {
        let mut draft = draft_with_codex_override(CodexOverride::default());
        draft.description = "  ".to_owned();
        draft.developer_instructions = String::new();

        let issues = validate_agent_draft(&draft);
        let fields = issues
            .iter()
            .map(|issue| issue.field.as_str())
            .collect::<Vec<_>>();

        assert_eq!(fields, vec!["description", "developerInstructions"]);
        assert!(issues
            .iter()
            .all(|issue| issue.code == "agent.required_field"));
    }

    #[test]
    fn unparseable_extra_toml_is_rejected() {
        let draft = draft_with_codex_override(CodexOverride {
            extra_toml: Some("[mcp_servers.docs\nurl = broken".to_owned()),
            ..CodexOverride::default()
        });

        let issues = validate_agent_draft(&draft);

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "agent.invalid_extra_toml");
    }

    #[test]
    fn extra_toml_must_not_redefine_reserved_top_level_keys() {
        let draft = draft_with_codex_override(CodexOverride {
            extra_toml: Some("model = \"gpt-5.4\"\n\n[mcp_servers.docs]\nurl = \"https://developers.openai.com/mcp\"\n".to_owned()),
            ..CodexOverride::default()
        });

        let issues = validate_agent_draft(&draft);

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "agent.reserved_extra_toml_key");
        assert_eq!(issues[0].native_field.as_deref(), Some("model"));
    }

    #[test]
    fn nickname_candidates_must_use_the_documented_ascii_character_set() {
        let draft = draft_with_codex_override(CodexOverride {
            nickname_candidates: vec![
                "Atlas Prime-2_x".to_owned(),
                "小明".to_owned(),
                "Echo!".to_owned(),
            ],
            ..CodexOverride::default()
        });

        let issues = validate_agent_draft(&draft);

        assert_eq!(issues.len(), 2);
        assert!(issues
            .iter()
            .all(|issue| issue.code == "agent.invalid_nickname"));
    }

    #[test]
    fn codex_builtin_agent_names_yield_a_shadowing_warning() {
        let mut draft = draft_with_codex_override(CodexOverride::default());
        draft.logical_name = "explorer".to_owned();

        let issues = validate_agent_draft(&draft);

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "agent.codex_builtin_shadowed");
        assert_eq!(issues[0].severity, ValidationSeverity::Warning);
        assert_eq!(issues[0].field, "logicalName");
    }

    #[test]
    fn builtin_names_stay_silent_without_a_codex_override() {
        let mut draft = draft_with_codex_override(CodexOverride::default());
        draft.logical_name = "worker".to_owned();
        draft.platform_overrides = BTreeMap::from([(
            AgentPlatform::Claude,
            PlatformOverride::Claude(ClaudeOverride::default()),
        )]);

        assert!(validate_agent_draft(&draft).is_empty());
    }

    #[test]
    fn extra_toml_with_only_unreserved_tables_passes() {
        let draft = draft_with_codex_override(CodexOverride {
            extra_toml: Some(
                "[mcp_servers.docs]\nurl = \"https://developers.openai.com/mcp\"\n".to_owned(),
            ),
            ..CodexOverride::default()
        });

        assert!(validate_agent_draft(&draft).is_empty());
    }
}
