use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_key: Option<PathBuf>,
    #[serde(default)]
    pub managed_key: bool,
}

impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        validate_id(&self.id)?;
        validate_fields(&self.name, &self.email)?;
        if self.managed_key && self.ssh_key.is_none() {
            return Err(format!(
                "身份 `{}` 标记了 managed_key，但没有 ssh_key",
                self.id
            ));
        }
        Ok(())
    }
}

pub fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("身份 ID 不能为空".to_string());
    }
    if !id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(format!(
            "身份 ID `{id}` 非法：只能包含 ASCII 字母、数字、下划线和连字符"
        ));
    }
    Ok(())
}

pub fn validate_fields(name: &str, email: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Git 用户名不能为空".to_string());
    }
    if email.trim().is_empty() {
        return Err("Git 邮箱不能为空".to_string());
    }
    if name.chars().any(char::is_control) || email.chars().any(char::is_control) {
        return Err("Git 用户名或邮箱不能包含换行、制表符等控制字符".to_string());
    }
    if !email.contains('@') || email.starts_with('@') || email.ends_with('@') {
        return Err(format!(
            "Git 邮箱 `{email}` 格式无效：需要包含 @ 且 @ 两侧非空"
        ));
    }
    if email.chars().any(char::is_whitespace) {
        return Err(format!("Git 邮箱 `{email}` 不能包含空白字符"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ids() {
        for id in ["work", "personal-2", "A_b"] {
            assert!(validate_id(id).is_ok(), "{id}");
        }
        for id in ["", "has space", "a/b", "中文", "../x"] {
            assert!(validate_id(id).is_err(), "{id}");
        }
    }

    #[test]
    fn validates_fields() {
        assert!(validate_fields("张三", "zhangsan@example.com").is_ok());
        assert!(validate_fields("", "a@example.com").is_err());
        assert!(validate_fields("Name", "not-an-email").is_err());
        assert!(validate_fields("Name\nOther", "a@example.com").is_err());
        assert!(validate_fields("Name", "a @example.com").is_err());
    }
}
