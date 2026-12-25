use std::env;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub active_file: PathBuf,
    pub backups_dir: PathBuf,
    pub ssh_dir: PathBuf,
}

impl Paths {
    pub fn discover() -> Result<Self> {
        let home = home::home_dir()
            .filter(|path| !path.as_os_str().is_empty())
            .context("无法确定当前用户的主目录")?;
        let home = absolute_path(&home)?;
        let config_dir = resolve_config_dir(&home)?;
        Ok(Self::new(home, config_dir))
    }

    pub fn new(home: PathBuf, config_dir: PathBuf) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            active_file: config_dir.join("active.gitconfig"),
            backups_dir: config_dir.join("backups"),
            ssh_dir: home.join(".ssh"),
            home,
            config_dir,
        }
    }

    /// 展开 `~` 并把相对路径解析成当前目录下的绝对路径。
    pub fn resolve_input_path(&self, input: &Path) -> Result<PathBuf> {
        absolute_path(&expand_tilde(input, &self.home))
    }
}

fn resolve_config_dir(home: &Path) -> Result<PathBuf> {
    if let Some(value) = nonempty_env("GITID_CONFIG_DIR") {
        return absolute_path(&PathBuf::from(value));
    }
    if let Some(value) = nonempty_env("XDG_CONFIG_HOME") {
        return absolute_path(&PathBuf::from(value).join("gitid"));
    }
    absolute_path(&home.join(".config").join("gitid"))
}

fn nonempty_env(name: &str) -> Option<std::ffi::OsString> {
    env::var_os(name).filter(|value| !value.is_empty())
}

fn expand_tilde(input: &Path, home: &Path) -> PathBuf {
    let text = input.as_os_str().to_string_lossy();
    if text == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        return home.join(rest);
    }
    input.to_path_buf()
}

pub fn absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir().context("无法获取当前目录")?.join(path))
    }
}

/// Git 配置文件中的绝对路径文本。Windows 上使用正斜杠，避免
/// Git config 的转义与 MSYS 路径转换产生歧义。
pub fn git_config_path_text(path: &Path) -> Result<String> {
    let raw = path
        .to_str()
        .with_context(|| format!("路径不是有效的 Unicode：{}", path.display()))?;
    #[cfg(windows)]
    {
        Ok(raw.replace('\\', "/"))
    }
    #[cfg(not(windows))]
    {
        Ok(raw.to_string())
    }
}

/// 同一路径在 Git 配置中可能出现的等价写法。
///
/// Windows 上旧版本写入的是带反斜杠的原始路径，新版本规范化为正斜杠。
/// `--unset-all --fixed-value` 按字面匹配，因此移除时要覆盖两种写法。
pub fn git_config_path_variants(path: &Path) -> Result<Vec<String>> {
    let raw = path
        .to_str()
        .with_context(|| format!("路径不是有效的 Unicode：{}", path.display()))?
        .to_string();
    let normalized = git_config_path_text(path)?;
    let mut variants = vec![raw];
    if variants[0] != normalized {
        variants.push(normalized);
    }
    Ok(variants)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_home_relative_paths_only() {
        let home = Path::new("/home/tester");
        assert_eq!(expand_tilde(Path::new("~"), home), PathBuf::from(home));
        assert_eq!(
            expand_tilde(Path::new("~/.ssh/id_ed25519_work"), home),
            home.join(".ssh/id_ed25519_work")
        );
        assert_eq!(
            expand_tilde(Path::new("~someone/key"), home),
            PathBuf::from("~someone/key")
        );
        assert_eq!(
            expand_tilde(Path::new("keys/private"), home),
            PathBuf::from("keys/private")
        );
    }
}
