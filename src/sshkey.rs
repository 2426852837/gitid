use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};

use crate::{fsutil, paths::Paths};

pub fn generated_key_path(paths: &Paths, id: &str) -> PathBuf {
    paths.ssh_dir.join(format!("id_ed25519_{id}"))
}

pub fn public_key_path(private: &Path) -> PathBuf {
    let mut name = private.as_os_str().to_os_string();
    name.push(".pub");
    PathBuf::from(name)
}

fn ssh_keygen(args: Vec<OsString>) -> Result<()> {
    let output = Command::new("ssh-keygen")
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .context("无法执行 ssh-keygen；请安装 OpenSSH，并确保 ssh-keygen 在 PATH 中")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "ssh-keygen 失败（退出码 {:?}）：{}",
            output.status.code(),
            stderr.trim()
        );
    }
    Ok(())
}

pub fn generate(private: &Path, comment: &str) -> Result<()> {
    let public = public_key_path(private);
    if private.exists() || public.exists() {
        bail!("目标密钥已存在，拒绝覆盖：{}", private.display());
    }
    if let Some(parent) = private.parent() {
        fsutil::create_private_dir(parent)?;
    }

    let args = vec![
        OsString::from("-q"),
        OsString::from("-t"),
        OsString::from("ed25519"),
        OsString::from("-f"),
        private.as_os_str().to_os_string(),
        OsString::from("-N"),
        OsString::from(""),
        OsString::from("-C"),
        OsString::from(comment),
    ];
    if let Err(err) = ssh_keygen(args) {
        // 成功前已经存在同名文件时不会走到这里；清理 ssh-keygen 可能留下的半成品。
        let _ = fs::remove_file(private);
        let _ = fs::remove_file(&public);
        return Err(err);
    }
    if !private.is_file() || !public.is_file() {
        let _ = fs::remove_file(private);
        let _ = fs::remove_file(&public);
        bail!(
            "ssh-keygen 返回成功，但没有找到完整的密钥对：{}",
            private.display()
        );
    }
    Ok(())
}

pub fn public_key_text(private: &Path) -> Result<Option<String>> {
    let public = public_key_path(private);
    match fs::read_to_string(&public) {
        Ok(text) => Ok(Some(text.trim_end_matches(['\r', '\n']).to_string())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("无法读取公钥文件 {}", public.display())),
    }
}

/// 判断两个路径是否指向同一个密钥文件。
///
/// 优先比较文件系统身份（可识别符号链接/硬链接），再以规范路径兜底。
pub fn paths_same_file(left: &Path, right: &Path) -> bool {
    if matches!(same_file::is_same_file(left, right), Ok(true)) {
        return true;
    }
    let comparable = |path: &Path| -> Option<String> {
        let canonical = fs::canonicalize(path).or_else(|_| crate::paths::absolute_path(path));
        let canonical = canonical.ok()?;
        let text = canonical.to_string_lossy().replace('\\', "/");
        #[cfg(windows)]
        {
            Some(text.to_lowercase())
        }
        #[cfg(not(windows))]
        {
            Some(text)
        }
    };
    matches!((comparable(left), comparable(right)), (Some(left), Some(right)) if left == right)
}

pub fn remove_key_pair(private: &Path) -> Result<()> {
    let public = public_key_path(private);
    let mut errors = Vec::new();
    for path in [private, public.as_path()] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => errors.push(format!("{}：{err}", path.display())),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        bail!("删除密钥文件失败：{}", errors.join("；"))
    }
}

pub fn warn_if_permissions_too_open(private: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = fs::metadata(private) {
            if metadata.permissions().mode() & 0o077 != 0 {
                eprintln!(
                    "警告: 私钥文件 {} 的权限过宽，ssh 可能拒绝使用。建议运行 chmod 600 后再推送。",
                    private.display()
                );
            }
        }
    }
    #[cfg(not(unix))]
    let _ = private;
}
