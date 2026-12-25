use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::fsutil;
use crate::paths::Paths;
use crate::profile::Profile;

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    /// 首次切换时 gitid 是否新建了原本不存在的 Git 全局配置文件。
    #[serde(default, skip_serializing_if = "is_false")]
    pub gitconfig_created: bool,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

fn default_version() -> u32 {
    CONFIG_VERSION
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            active: None,
            gitconfig_created: false,
            profiles: Vec::new(),
        }
    }
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        let text = match fs::read_to_string(&paths.config_file) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("无法读取身份库 {}", paths.config_file.display()));
            }
        };
        let config: Self = toml::from_str(&text).with_context(|| {
            format!(
                "身份库 {} 不是有效的 TOML，或字段格式不正确",
                paths.config_file.display()
            )
        })?;
        config
            .validate()
            .with_context(|| format!("身份库 {} 内容无效", paths.config_file.display()))?;
        Ok(config)
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        self.validate().map_err(anyhow::Error::msg)?;
        fsutil::create_private_dir(&paths.config_dir)?;
        let mut text = toml::to_string_pretty(self).context("无法序列化身份库")?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        fsutil::atomic_write(&paths.config_file, text.as_bytes(), 0o600)
            .with_context(|| format!("无法写入身份库 {}", paths.config_file.display()))
    }

    fn validate(&self) -> Result<()> {
        if self.version != CONFIG_VERSION {
            bail!(
                "不支持的身份库版本 {}（当前程序支持版本 {}）",
                self.version,
                CONFIG_VERSION
            );
        }
        let mut seen = HashSet::new();
        for profile in &self.profiles {
            profile.validate().map_err(anyhow::Error::msg)?;
            if !seen.insert(profile.id.as_str()) {
                bail!("身份库中存在重复的身份 ID `{}`", profile.id);
            }
        }
        Ok(())
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_optional_active_and_private_key_flag() {
        let config = Config {
            version: 1,
            active: None,
            gitconfig_created: false,
            profiles: vec![Profile {
                id: "work".into(),
                name: "张三".into(),
                email: "zhangsan@example.com".into(),
                ssh_key: Some(PathBuf::from("/home/test/.ssh/id_ed25519_work")),
                managed_key: true,
            }],
        };
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(!text.contains("active ="));
        assert!(!text.contains("gitconfig_created ="));
        assert!(text.contains("managed_key = true"));
        let decoded: Config = toml::from_str(&text).unwrap();
        assert_eq!(decoded.profiles, config.profiles);
    }

    use std::path::PathBuf;
}
